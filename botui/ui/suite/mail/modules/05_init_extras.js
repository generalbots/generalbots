/* Mail app — split from mail/mail.js for #1731 */
  function initMail() { // #4752 bind before either boot path so bulk selection works
    document.body.removeEventListener("change", handleCheckboxChange);
    document.body.addEventListener("change", handleCheckboxChange);
    if (window.GBMailBoot && typeof window.GBMailBoot.start === "function") {
      window.GBMailBoot.start();
      return;
    }
    initFolderHandlers();
    // The desktop shell injects the Mail fragment after htmx's initial pass,
    // so process it before the first folder load or the list never leaves its
    // loading spinner.
    if (typeof htmx === "undefined") return;
    var win = document.getElementById("window-body-mail");
    if (win) htmx.process(win);
    if (window.GBMailSearch && window.GBMailSearch.restore()) return;
    var list = document.getElementById("mail-list");
    if (list) {
      htmx.ajax("GET", "/api/ui/email/list?folder=inbox",
        { target: "#mail-list", swap: "innerHTML" });
    } else {
      var unifiedItem = document.querySelector('.nav-item[data-folder="unified"]');
      if (unifiedItem) htmx.trigger(unifiedItem, "click");
    }
  }
  function mailJs(value) {
    var escaped = window.GBMailSanitize ? window.GBMailSanitize.escapeJsAttr(value)
      : mailEscape(value).replace(/\\/g, "\\\\").replace(/&#39;/g, "\\'");
    return escaped.replace(/\r/g, "\\r").replace(/\n/g, "\\n");
  }
  function mailText(value) {
    return window.GBMailSanitize ? window.GBMailSanitize.escapeText(value) : mailEscape(value);
  }
  function snoozeEmail(emailId, preset) {
    fetch("/api/email/snooze", {
      method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email_ids: [emailId], preset: preset })
    }).then(function (r) { return r.json(); }).then(function (res) {
      if (!res || res.snoozed_count === undefined) throw new Error("Snooze failed");
      if (typeof window.showNotification === "function") {
        window.showNotification("Snoozed until " +
          gbFormatDateTime(new Date(res.snooze_until)), "success");
      }
    }).catch(function (err) {
      if (typeof window.showNotification === "function") {
        window.showNotification("Snooze error: " + err.message, "error");
      }
    });
  }
  function loadSmartReplies(emailId) {
    if (window.GBMailSmartReply && typeof window.GBMailSmartReply.load === "function") {
      window.GBMailSmartReply.load(emailId);
    }
  }
  function useSmartReply(text, sourceId) {
    if (window.GBMailSmartReply && typeof window.GBMailSmartReply.use === "function") {
      window.GBMailSmartReply.use(text, sourceId);
      return;
    }
    // #3838 — the chip handler must never be a silent no-op: without the
    // Smart Reply module, open Compose once and apply the chosen text.
    var body = document.getElementById("compose-body");
    var modal = document.getElementById("compose-modal");
    var alreadyOpen = !!modal && (modal.open === true ||
      (typeof modal.hasAttribute === "function" && modal.hasAttribute("open")));
    if (!alreadyOpen && typeof window.openCompose === "function") window.openCompose();
    if (!body || text == null || String(text) === "") return;
    body.textContent = String(text);
    if (typeof body.focus === "function") body.focus();
    if (typeof body.dispatchEvent === "function" && typeof window.Event === "function") {
      body.dispatchEvent(new window.Event("input", { bubbles: true }));
    }
  }
  function loadNudgesForEmail(emailId, userId) {
    var banner = document.getElementById("nudges-banner-" + emailId);
    if (!banner) return;
    fetch("/api/email/nudges", {
      method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ user_id: userId || "00000000-0000-0000-0000-000000000000" })
    }).then(function (r) { return r.json(); }).then(function (res) {
      var mine = res && Array.isArray(res.nudges)
        ? res.nudges.filter(function (n) { return n.email_id === emailId; }) : [];
      if (!mine.length) return;
      // #2953: never interpolate raw API values into an HTML string.
      banner.innerHTML = mine.map(function (n) {
        return '<div class="nudge-item">No reply sent for ' + mailText(n.days_ago) +
          ' day(s) — <button onclick="dismissNudge(\'' + mailJs(n.email_id) +
          '\')">Dismiss</button></div>';
      }).join("");
    }).catch(function (err) {
      /* Best-effort nudge suggestions; inbox remains usable without them. */
      console.debug("[gb-mail] Nudge fetch failed:", err);
    });
  }
  function dismissNudge(emailId) {
    fetch("/api/email/nudge/dismiss", {
      method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify(emailId)
    }).then(function () {
      var banner = document.getElementById("nudges-banner-" + emailId);
      if (banner) banner.innerHTML = "";
    }).catch(function (err) {
      /* Best-effort nudge dismiss; UI is already updated optimistically. */
      console.debug("[gb-mail] Nudge dismiss failed:", err);
    });
  }

  // ---- Invitations (#3212) --------------------------------------------------
  // Two shapes are answered here: the platform's iMIP REQUEST (`Invitation: …`
  // + `invite.ics`, METHOD:REQUEST, UID = event id — botcalendar::imip) and the
  // legacy `Meeting: …` + `When: …` text. The old parser only knew the legacy.
  function mailEscape(value) {
    return String(value == null ? "" : value).replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function inviteText(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }
  function accessToken() {
    return typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
  }
  // Signed-in address: JWT `email` claim first, then the primary mail account.
  function signedInAddress(token) {
    var parts = String(token || "").split(".");
    if (parts.length > 1) {
      try {
        var claims = JSON.parse(decodeURIComponent(escape(atob(
          parts[1].replace(/-/g, "+").replace(/_/g, "/")))));
        var claim = claims.email || claims.preferred_username || "";
        if (claim) return String(claim).trim().toLowerCase();
      } catch (err) { console.debug("[mail] token has no readable email claim", err); }
    }
    var accounts = window.MailAccounts || [];
    var account = accounts.filter(function (a) { return a && a.is_primary; })[0] || accounts[0];
    return account && account.email ? String(account.email).trim().toLowerCase() : "";
  }
  /** Pure: which invitation (if any) this message delivers. */
  function invitationShape(subject, attachmentNames) {
    var title = String(subject || "").trim();
    var ics = (attachmentNames || []).filter(function (n) {
      return /\.ics$/i.test(String(n || ""));
    })[0] || "";
    if (/^invitation:/i.test(title)) return ics ? { kind: "imip", ics: ics } : null;
    if (/^cancelled:/i.test(title)) return ics ? { kind: "cancelled", ics: ics } : null;
    if (/^meeting:/i.test(title)) return { kind: "meeting", ics: "" };
    return null;
  }
  /** Pure: the actionable part of a delivered VCALENDAR, or null. */
  function parseInviteIcs(raw) {
    // RFC 5545 folding: a CRLF followed by space/tab continues a line.
    var text = String(raw || "").replace(/\r?\n[ \t]/g, "");
    var property = function (name) {
      var found = new RegExp("^" + name + "[^:\\r\\n]*:(.+)$", "im").exec(text);
      return found ? found[1].trim() : "";
    };
    if (property("METHOD").toUpperCase() !== "REQUEST") return null;
    var uid = property("UID");
    if (!/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(uid)) return null;
    return { eventId: uid.toLowerCase(), title: property("SUMMARY") };
  }
  function setInviteBusy(host, busy) {
    var buttons = host.querySelectorAll(".invite-rsvp");
    for (var i = 0; i < buttons.length; i += 1) buttons[i].disabled = !!busy;
    if (busy) host.dataset.busy = "1";
    else delete host.dataset.busy;
  }

  function inviteStatusLabel(status) {
    if (status === "accepted") return inviteText("mail-invite-accepted", "Invitation accepted");
    if (status === "declined") return inviteText("mail-invite-declined", "Invitation declined");
    if (status === "tentative") return inviteText("mail-invite-tentative", "Invitation marked maybe");
    return inviteText("calendar-rsvp-pending", "Pending");
  }
  // Answered invitations keep a status line and lose the buttons, so a guest
  // cannot answer twice and the pane reflects the stored attendee row.
  function showInviteAnswered(host, status) {
    host.dataset.rsvp = status;
    var buttons = host.querySelectorAll(".invite-rsvp");
    for (var i = 0; i < buttons.length; i += 1) dropInvite(buttons[i]);
    var line = host.querySelector(".mail-invite-status");
    if (line) line.textContent = inviteStatusLabel(status);
  }
  function dropInvite(host) {
    if (host.parentNode) host.parentNode.removeChild(host);
  }
  // Buttons start disabled: the event id exists only after the ICS is read.
  function inviteButtons(actions, kind) {
    var host = document.createElement("span");
    host.className = "mail-invite-actions";
    host.dataset.kind = kind;
    var choices = [["accepted", "action-accept", "Accept", "btn-primary"]];
    if (kind === "imip") choices.push(["tentative", "calendar-rsvp-tentative", "Maybe", "btn-secondary"]);
    choices.push(["declined", "action-decline", "Decline", "btn-secondary"]);
    // Text comes from gbT (the JS path); a literal data-i18n attribute is only
    // used in markup, never assembled from variables.
    host.innerHTML = choices.map(function (choice) {
      return '<button type="button" class="invite-rsvp invite-rsvp-' + choice[0] + " " +
        choice[3] + '" data-rsvp-status="' + choice[0] + '" disabled>' +
        mailEscape(inviteText(choice[1], choice[2])) + "</button>";
    }).join(" ") + ' <span class="mail-invite-status" role="status" aria-live="polite"></span>';
    actions.appendChild(host);
    return host;
  }
  // The attendee row is the evidence of the answer; hide actions once answered.
  function refreshInviteState(host, eventId, email) {
    if (!mailHasSession() || !email || !eventId) return;
    var url = "/api/calendar/events/" + encodeURIComponent(eventId) + "/attendees";
    mailFetch(url).then(function (r) {
      return r.ok ? r.json() : null;
    }).then(function (rows) {
      var mine = (Array.isArray(rows) ? rows : []).filter(function (row) {
        return String(row.email || "").toLowerCase() === email;
      })[0];
      if (mine && mine.status && mine.status !== "pending") showInviteAnswered(host, mine.status);
    }).catch(function (err) { console.debug("[mail] attendee state unavailable", err); });
  }
  function injectImipAction(view, shape, actions) {
    var attachment = null;
    var all = view.querySelectorAll(".mail-attachment");
    for (var i = 0; i < all.length && !attachment; i += 1) {
      if (String(all[i].dataset.attachmentName || "").toLowerCase() === shape.ics.toLowerCase()) {
        attachment = all[i];
      }
    }
    var token = accessToken();
    if (!attachment || !mailHasSession()) return;
    var host = inviteButtons(actions, "imip");
    var url = "/api/ui/email/" + encodeURIComponent(attachment.dataset.emailId || "") +
      "/attachment/" + encodeURIComponent(attachment.dataset.attachmentIndex || "");
    mailFetch(url)
      .then(function (r) { return r.ok ? r.text() : ""; })
      .then(function (raw) {
        var invite = parseInviteIcs(raw);
        // Not a REQUEST, or not an event of this workspace: nothing to answer.
        if (!invite) return dropInvite(host);
        host.dataset.eventId = invite.eventId;
        host.dataset.inviteEmail = signedInAddress(token);
        setInviteBusy(host, false);
        refreshInviteState(host, invite.eventId, host.dataset.inviteEmail);
      })
      .catch(function (err) {
        console.warn("[mail] invitation part unreadable", err);
        dropInvite(host);
      });
  }
  // Legacy `Meeting:` invitations: local event on Accept + a mail answer.
  function injectLegacyMeetingAction(view, subject, actions) {
    var bodyEl = view.querySelector(".mail-body");
    var text = bodyEl ? (bodyEl.innerText || bodyEl.textContent || "") : "";
    var when = text.match(/When:\s*(\d{4}-\d{2}-\d{2}T\d{2}:\d{2})(?:\s*(?:-|to)\s*(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}))?/i);
    if (!when) return;
    var id = text.match(/Event ID:\s*([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})/i);
    // The organizer's address rides on the Reply action of the fragment.
    var reply = actions.querySelector("[data-reply-from]");
    var raw = reply ? (reply.getAttribute("data-reply-from") || "") : "";
    var address = raw.match(/<([^<>]+)>/);
    var host = inviteButtons(actions, "meeting");
    host.dataset.meetingTitle = subject.replace(/^meeting:\s*/i, "");
    host.dataset.meetingStart = when[1];
    host.dataset.meetingEnd = when[2] || "";
    host.dataset.organizer = (address ? address[1] : raw).trim();
    host.dataset.eventId = id ? id[1] : "";
    host.dataset.inviteEmail = signedInAddress(accessToken());
    setInviteBusy(host, false);
  }
  /** Entry point kept for the message-pane lifecycle (htmx:afterSwap). */
  function injectMeetingAction() {
    var view = document.querySelector("#mail-content .mail-content-view") ||
      document.querySelector("#mail-content .thread-view");
    if (!view || view.dataset.meetingChecked) return;
    view.dataset.meetingChecked = "1";
    var titleEl = view.querySelector("h2");
    var actions = view.querySelector(".mail-actions");
    if (!actions) return;
    var names = [];
    var all = view.querySelectorAll(".mail-attachment");
    for (var i = 0; i < all.length; i += 1) names.push(all[i].dataset.attachmentName || "");
    var subject = titleEl ? titleEl.textContent.trim() : "";
    var shape = invitationShape(subject, names);
    if (!shape || shape.kind === "cancelled") return;
    if (shape.kind === "meeting") return injectLegacyMeetingAction(view, subject, actions);
    return injectImipAction(view, shape, actions);
  }
  // One JSON POST helper; it rejects on any non-2xx so a failure is visible.
  function postJson(url, token, payload) {
    var headers = { "Content-Type": "application/json" };
    if (token) headers.Authorization = "Bearer " + token;
    return mailFetch(url, {
      method: "POST",
      headers: headers,
      body: JSON.stringify(payload),
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response;
    });
  }
  function answerInvite(host, status) {
    if (!host || host.dataset.busy === "1") return;
    var token = accessToken();
    if (!mailHasSession()) return;
    var legacy = host.dataset.kind === "meeting";
    var email = host.dataset.inviteEmail || signedInAddress(token);
    var eventId = host.dataset.eventId || "";
    var start = host.dataset.meetingStart || "";
    var form = new URLSearchParams();
    form.append("title", host.dataset.meetingTitle || "Meeting");
    form.append("start", start);
    form.append("end", host.dataset.meetingEnd || start);
    setInviteBusy(host, true);
    // Accepting a legacy invite also saves it locally; iMIP events already are.
    var save = legacy && status === "accepted"
      ? mailFetch("/api/calendar/event/save", {
        method: "POST",
        headers: {
          "Content-Type": "application/x-www-form-urlencoded",
        },
        body: form,
      }).then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return true;
      })
      : Promise.resolve(true);
    save.then(function () {
      if (!eventId) return null;
      if (!email) throw new Error("no signed-in address");
      return postJson("/api/calendar/events/" + encodeURIComponent(eventId) + "/rsvp",
        token, { email: email, status: status, comment: "" });
    }).then(function () {
      return legacy ? sendMeetingRsvp(host, token, status) : null;
    }).then(function () {
      setInviteBusy(host, false);
      showInviteAnswered(host, status);
    }).catch(function (err) {
      console.warn("[mail] meeting RSVP failed", err);
      setInviteBusy(host, false);
      var line = host.querySelector(".mail-invite-status");
      if (line) line.textContent = inviteText("mail-invite-rsvp-failed", "Could not save your answer.");
    });
  }
  // RSVP back to the organizer: answering is a two-way calendar transaction.
  function sendMeetingRsvp(host, token, status) {
    var to = host.dataset.organizer || "";
    var accounts = window.MailAccounts || [];
    var account = accounts.filter(function (a) { return a.is_primary; })[0] || accounts[0];
    if (!to || !account) return Promise.resolve(false);
    var accepted = status === "accepted";
    var title = host.dataset.meetingTitle || "Meeting";
    var when = host.dataset.meetingStart || "";
    return postJson("/api/email/send", token, {
      account_id: String(account.id || ""),
      to: to,
      is_html: false,
      subject: inviteText(accepted ? "mail-rsvp-subject" : "mail-rsvp-declined-subject",
        (accepted ? "Accepted" : "Declined") + " meeting invitation: " + title),
      body: inviteText(accepted ? "mail-rsvp-body" : "mail-rsvp-declined-body",
        (accepted ? "I accept" : "I decline") + " your meeting invitation. When: " + when),
    });
  }

  function initEmailExtras() {
    document.querySelectorAll(".nudges-banner[data-email-id]").forEach(function (el) {
      loadNudgesForEmail(el.dataset.emailId);
    });
    document.querySelectorAll(".smart-reply-chips[data-email-id]").forEach(function (el) {
      loadSmartReplies(el.dataset.emailId);
    });
    injectMeetingAction();
  }
  document.body.addEventListener("click", function (event) {
    var target = event.target;
    var rsvp = target && target.closest ? target.closest("#mail-content .invite-rsvp") : null;
    if (!rsvp) return;
    var card = rsvp.parentNode;
    // The legacy plain-text invitation has no event id to sync; it still has
    // an organizer address, so its answer is a mail reply.
    if (card && (card.dataset.kind === "meeting" || card.dataset.eventId)) {
      answerInvite(card, rsvp.dataset.rsvpStatus);
    }
  });
  document.body.addEventListener("htmx:afterSwap", function (evt) {
    var target = evt.detail.target || {};
    if (target.id === "mail-content") setTimeout(initEmailExtras, 0);
    else if (target.id === "main-content" && document.querySelector(".mail-layout")) initMail();
  });
  window.snoozeEmail = snoozeEmail; window.loadSmartReplies = loadSmartReplies;
  window.useSmartReply = useSmartReply; window.loadNudgesForEmail = loadNudgesForEmail;
  window.dismissNudge = dismissNudge; window.initEmailExtras = initEmailExtras;
  // Exposed for the offline iMIP parser regression (#3212).
  window.GBMailInvites = {
    invitationShape: invitationShape,
    parseInviteIcs: parseInviteIcs,
    signedInAddress: signedInAddress,
  };
  if (document.readyState === "loading") {
    (function(){ var __cb = initMail; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
  } else {
    initMail();
  }
  // Reply/Forward from the message pane must use the JSON compose modal:
  // the old inline hx-post form omitted account_id and got a 415. The
  // capture-phase listener runs before htmx's delegated click handler.
  (function () {
    function senderAddress(raw) {
      var value = String(raw || "").trim();
      var match = value.match(/<([^>]+)>/);
      return match ? match[1] : value;
    }
    document.addEventListener("click", function (event) {
      var target = event.target;
      var button = target && target.closest
        ? target.closest("#mail-content button[data-reply-from], #mail-content button[data-forward-from]")
        : null;
      if (!button || typeof window.openCompose !== "function") return;
      event.preventDefault();
      event.stopPropagation();
      var forward = button.hasAttribute("data-forward-from");
      var from = button.getAttribute(forward ? "data-forward-from" : "data-reply-from") || "";
      var subject = button.getAttribute(forward ? "data-forward-subject" : "data-reply-subject") || "";
      var replyAll = button.getAttribute("data-reply-to") || "";
      var replyCc = button.getAttribute("data-reply-cc") || "";
      var inReplyTo = button.getAttribute("data-in-reply-to") || "";
      if (!forward && window.GBMailReply && typeof window.GBMailReply.beginFromButton === "function") {
        if (window.GBMailReply.beginFromButton(button)) return;
      }
      window.openCompose();
      if (typeof window.loadMailAccounts === "function") window.loadMailAccounts(true);
      var sub = document.getElementById("compose-subject");
      var toValue = forward ? "" : (replyAll || senderAddress(from));
      var ccValue = forward ? "" : replyCc;
      if (window.GBRecipientChips && typeof window.GBRecipientChips.setValues === "function") {
        window.GBRecipientChips.setValues({ to: toValue, cc: ccValue, bcc: "" });
      } else {
        var to = document.getElementById("compose-to");
        if (to) to.value = toValue;
        var ccField = document.querySelector('#compose-form input[name="cc"]');
        if (ccField) ccField.value = ccValue;
      }
      if (sub) sub.value = subject;
      // #3075 — "Reply all" answers the sender and carries the other
      // recipients in Cc. Every value here is a bare address, so the
      // `type=email` validation accepts it and the send API parses it.
      var ccRow = document.querySelector("#compose-form .cc-bcc");
      if (ccRow && replyCc) ccRow.style.display = "flex";
      // #3075 — the reply keeps the original Message-ID so the recipient's
      // client files it in the same conversation.
      var thread = document.getElementById("compose-in-reply-to");
      if (thread) thread.value = forward ? "" : inReplyTo;
    }, true);
  })();

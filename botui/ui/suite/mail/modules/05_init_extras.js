/* Mail app — split from mail/mail.js for #1731 */

  function initMail() {
    initFolderHandlers();

    document.body.removeEventListener("change", handleCheckboxChange);
    document.body.addEventListener("change", handleCheckboxChange);

    // The desktop shell injects the Mail fragment after htmx's initial pass,
    // so its hx-get buttons are not bound. Process the injected window before
    // triggering the first folder load; otherwise the list stays on its
    // loading spinner forever.
    if (typeof htmx !== "undefined") {
      var win = document.getElementById("window-body-mail");
      if (win) htmx.process(win);
      var list = document.getElementById("mail-list");
      if (list) {
        htmx.ajax("GET", "/api/ui/email/list?folder=inbox",
          { target: "#mail-list", swap: "innerHTML" });
      } else {
        var unifiedItem = document.querySelector('.nav-item[data-folder="unified"]');
        if (unifiedItem) htmx.trigger(unifiedItem, "click");
      }
    }
  }

  window.openCompose = openCompose;
  window.closeCompose = closeCompose;
  window.minimizeCompose = minimizeCompose;
  window.toggleCcBcc = toggleCcBcc;
  window.toggleScheduleMenu = toggleScheduleMenu;
  window.scheduleSend = scheduleSend;
  window.openCustomSchedule = openCustomSchedule;
  window.closeScheduleModal = closeScheduleModal;
  window.confirmSchedule = confirmSchedule;
  window.prepareSubmit = prepareSubmit;
  window.formatText = formatText;
  window.openTemplates = openTemplates;
  window.closeTemplates = closeTemplates;
  window.openSignatures = openSignatures;
  window.closeSignatures = closeSignatures;
  window.openRules = openRules;
  window.closeRules = closeRules;
  window.openAutoResponder = openAutoResponder;
  window.closeAutoResponder = closeAutoResponder;
  window.saveAutoResponder = saveAutoResponder;
  window.openLabelManager = openLabelManager;
  window.toggleSelectAll = toggleSelectAll;
  window.updateBulkActions = updateBulkActions;
  window.refreshMailList = refreshMailList;
  window.insertSignature = insertSignature;
  window.showTemplateSelector = showTemplateSelector;
  window.attachFile = attachFile;
  window.insertLink = insertLink;
  window.insertImage = insertImage;
  window.saveDraft = saveDraft;
  window.createNewTemplate = createNewTemplate;
  window.createNewSignature = createNewSignature;
  window.createNewRule = createNewRule;
  window.archiveSelected = archiveSelected;
  window.markAsRead = markAsRead;
  window.addLabelToSelected = addLabelToSelected;
  window.deleteSelected = deleteSelected;
  window.openAddAccount = openAddAccount;
  window.closeAddAccount = closeAddAccount;
  window.saveAccount = saveAccount;
  window.toggleSearchFilters = toggleSearchFilters;
  window.applySearchFilters = applySearchFilters;
  window.loadUnifiedInbox = loadUnifiedInbox;
  window.searchAllAccounts = searchAllAccounts;
  window.handleSearchInput = handleSearchInput;
  window.saveLabel = saveLabel;
  window.saveSignature = saveSignature;
  window.saveRule = saveRule;
  window.saveTemplate = saveTemplate;

  function snoozeEmail(emailId, preset) {
    fetch("/api/email/snooze", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email_ids: [emailId], preset: preset })
    })
      .then(function (r) { return r.json(); })
      .then(function (res) {
        if (res && res.snoozed_count !== undefined) {
          if (typeof window.showNotification === "function") {
            window.showNotification("Snoozed until " + gbFormatDateTime(new Date(res.snooze_until)), "success");
          }
        } else {
          throw new Error("Snooze failed");
        }
      })
      .catch(function (err) {
        if (typeof window.showNotification === "function") {
          window.showNotification("Snooze error: " + err.message, "error");
        }
      });
  }

  function loadSmartReplies(emailId) {
    var container = document.getElementById("smart-reply-" + emailId);
    if (!container) return;
    fetch("/api/ai/generate-reply", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email_id: emailId })
    })
      .then(function (r) { return r.json(); })
      .then(function (res) {
        if (res && Array.isArray(res.suggestions) && res.suggestions.length) {
          var chips = res.suggestions.map(function (s) {
            // #2953: model-produced text is untrusted; escape it before it
            // becomes markup, otherwise an <img> tracking pixel can load.
            var safeJs = window.GBMailSanitize
              ? window.GBMailSanitize.escapeJsAttr(s)
              : String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;")
                .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "\\'");
            var safeHtml = window.GBMailSanitize
              ? window.GBMailSanitize.escapeText(s)
              : String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;")
                .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
            return '<button class="smart-reply-chip" onclick="useSmartReply(\'' +
              safeJs + '\')">' + safeHtml + '</button>';
          }).join("");
          container.innerHTML =
            '<div class="smart-reply-label">Smart replies</div>' + chips;
        }
      })
      .catch(function (err) {
        /* Best-effort smart-reply suggestions; compose remains fully usable. */
        console.debug("[gb-mail] Smart reply fetch failed:", err);
      });
  }

  function useSmartReply(text) {
    var body = document.getElementById("compose-body");
    if (body) {
      body.textContent = text;
      body.focus();
    }
    if (typeof openCompose === "function") {
      openCompose();
    } else {
      var modal = document.getElementById("compose-modal");
      if (modal && modal.showModal) modal.showModal();
    }
  }

  function loadNudgesForEmail(emailId, userId) {
    var banner = document.getElementById("nudges-banner-" + emailId);
    if (!banner) return;
    fetch("/api/email/nudges", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ user_id: userId || "00000000-0000-0000-0000-000000000000" })
    })
      .then(function (r) { return r.json(); })
      .then(function (res) {
        if (res && Array.isArray(res.nudges)) {
          var mine = res.nudges.filter(function (n) { return n.email_id === emailId; });
          if (mine.length) {
            banner.innerHTML = mine.map(function (n) {
              // #2953: never interpolate raw API values into an HTML string.
              var escape = window.GBMailSanitize
                ? window.GBMailSanitize.escapeText
                : function (v) {
                  return String(v).replace(/&/g, "&amp;").replace(/</g, "&lt;")
                    .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
                };
              var escapeAttr = window.GBMailSanitize
                ? window.GBMailSanitize.escapeJsAttr
                : function (v) {
                  return escape(v).replace(/&#39;/g, "'")
                    .replace(/\\/g, "\\\\").replace(/'/g, "\\'");
                };
              return '<div class="nudge-item">No reply sent for ' + escape(n.days_ago) +
                ' day(s) — <button onclick="dismissNudge(\'' + escapeAttr(n.email_id) +
                '\')">Dismiss</button></div>';
            }).join("");
          }
        }
      })
      .catch(function (err) {
        /* Best-effort nudge suggestions; inbox remains usable without them. */
        console.debug("[gb-mail] Nudge fetch failed:", err);
      });
  }

  function dismissNudge(emailId) {
    fetch("/api/email/nudge/dismiss", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(emailId)
    })
      .then(function () {
        var banner = document.getElementById("nudges-banner-" + emailId);
        if (banner) banner.innerHTML = "";
      })
      .catch(function (err) {
        /* Best-effort nudge dismiss; UI is already updated optimistically. */
        console.debug("[gb-mail] Nudge dismiss failed:", err);
      });
  }

  // A meeting invitation is a normal email with `Meeting: <title>` in the
  // subject and `When: YYYY-MM-DDTHH:MM` in the body. Offering Accept in the
  // message pane lets the recipient put it on their own calendar without a
  // separate compose/meeting dialog.
  function injectMeetingAction() {
    var view = document.querySelector("#mail-content .mail-content-view");
    if (!view || view.dataset.meetingChecked) return;
    view.dataset.meetingChecked = "1";
    var titleEl = view.querySelector("h2");
    var subject = titleEl ? titleEl.textContent.trim() : "";
    if (!/^meeting:/i.test(subject)) return;
    var bodyEl = view.querySelector(".mail-body");
    var text = bodyEl ? (bodyEl.innerText || bodyEl.textContent || "") : "";
    var when = text.match(/When:\s*(\d{4}-\d{2}-\d{2}T\d{2}:\d{2})(?:\s*(?:-|to)\s*(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}))?/i);
    var eventId = text.match(/Event ID:\s*([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})/i);
    var actions = view.querySelector(".mail-actions");
    if (!when || !actions) return;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "accept-meeting";
    button.setAttribute("data-i18n", "action-accept");
    button.textContent = window.gbT ? window.gbT("action-accept", "Accept") : "Accept";
    button.dataset.meetingTitle = subject.replace(/^meeting:\s*/i, "");
    button.dataset.meetingStart = when[1];
    button.dataset.meetingEnd = when[2] || "";
    button.dataset.eventId = eventId ? eventId[1] : "";
    // The organizer's address is carried on the Reply action by the message
    // fragment; reuse it for the RSVP so accepting an invite answers the
    // sender, not an address parsed out of rendered prose.
    var reply = actions.querySelector("[data-reply-from]");
    if (reply) {
      var raw = reply.getAttribute("data-reply-from") || "";
      var addr = raw.match(/<([^<>]+)>/);
      button.dataset.organizer = (addr ? addr[1] : raw).trim();
    }
    actions.appendChild(button);
    var decline = document.createElement("button");
    decline.type = "button";
    decline.className = "decline-meeting";
    decline.setAttribute("data-i18n", "action-decline");
    decline.textContent = window.gbT ? window.gbT("action-decline", "Decline") : "Decline";
    ["meetingTitle", "meetingStart", "meetingEnd", "organizer", "eventId"].forEach(function (field) {
      decline.dataset[field] = button.dataset[field];
    });
    actions.appendChild(decline);
  }

  // RSVP back to the organizer so accepting an invite is a two-way calendar
  // transaction, as in a real collaboration suite. The calendar event is
  // already local; this answer goes to the address on the original message.
  function sendMeetingRsvp(button, token, accepted) {
    var to = button.dataset.organizer || "";
    var accounts = window.MailAccounts || [];
    var account = accounts.filter(function (a) { return a.is_primary; })[0] || accounts[0];
    if (!to || !account) return Promise.resolve(false);
    var t = window.gbT || function (key, fallback) { return fallback; };
    var when = button.dataset.meetingStart || "";
    var title = button.dataset.meetingTitle || "Meeting";
    var subject = accepted
      ? t("mail-rsvp-subject", "Accepted meeting invitation: " + title, { title: title })
      : t("mail-rsvp-declined-subject", "Declined meeting invitation: " + title, { title: title });
    var body = accepted
      ? t("mail-rsvp-body", "I accept your meeting invitation. When: " + when, { when: when })
      : t("mail-rsvp-declined-body", "I decline your meeting invitation. When: " + when, { when: when });
    return fetch("/api/email/send", {
      method: "POST",
      headers: {
        Authorization: "Bearer " + token,
        "Content-Type": "application/json",
      },
      body: JSON.stringify({
        account_id: String(account.id || ""),
        to: to,
        subject: subject,
        body: body,
        is_html: false,
      }),
    })
      .then(function (response) {
        var ok = response.ok;
        if (button.dataset.eventId && ok) {
          fetch("/api/calendar/events/" + encodeURIComponent(button.dataset.eventId) + "/rsvp", {
            method: "POST",
            headers: {
              Authorization: "Bearer " + token,
              "Content-Type": "application/json",
            },
            body: JSON.stringify({
              email: account.email || "",
              status: accepted ? "accepted" : "declined",
              comment: "",
            }),
          }).catch(function (err) {
            console.debug("[mail] attendee status sync skipped", err);
          });
        }
        return ok;
      })
      .catch(function (err) {
        console.warn("[mail] meeting RSVP failed", err);
        return false;
      });
  }

  function respondMeeting(button, accepted) {
    var token = typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
    if (!token) return;
    var t = window.gbT || function (key, fallback) { return fallback; };
    var status = document.getElementById("meeting-accept-status");
    if (!status) {
      status = document.createElement("span");
      status.id = "meeting-accept-status";
      status.setAttribute("role", "status");
      status.setAttribute("aria-live", "polite");
      button.parentNode.appendChild(status);
    }

    function finish(saved) {
      if (!saved) { status.textContent = ""; return; }
      status.textContent = accepted
        ? t("contacts-calendar-response-accepted", "Accepted")
        : t("contacts-calendar-response-declined", "Declined");
      button.disabled = true;
      var other = button.parentNode.querySelector(accepted ? ".decline-meeting" : ".accept-meeting");
      if (other) other.disabled = true;
      sendMeetingRsvp(button, token, accepted).then(function (sent) {
        if (!sent) status.setAttribute("data-rsvp", "failed");
      });
    }

    if (!accepted) { finish(true); return; }
    var form = new URLSearchParams();
    form.append("title", button.dataset.meetingTitle || "Meeting");
    form.append("start", button.dataset.meetingStart);
    form.append("end", button.dataset.meetingEnd || button.dataset.meetingStart);
    fetch("/api/calendar/event/save", {
      method: "POST",
      headers: {
        Authorization: "Bearer " + token,
        "Content-Type": "application/x-www-form-urlencoded",
      },
      body: form,
    })
      .then(function (response) { finish(response.ok); })
      .catch(function () { status.textContent = ""; });
  }

  function initEmailExtras() {
    var banners = document.querySelectorAll(".nudges-banner[data-email-id]");
    banners.forEach(function (el) {
      loadNudgesForEmail(el.dataset.emailId);
    });
    var chips = document.querySelectorAll(".smart-reply-chips[data-email-id]");
    chips.forEach(function (el) {
      loadSmartReplies(el.dataset.emailId);
    });
    injectMeetingAction();
  }

  document.body.addEventListener("click", function (event) {
    var button = event.target && event.target.closest
      ? event.target.closest("#mail-content button.accept-meeting, #mail-content button.decline-meeting")
      : null;
    if (button) respondMeeting(button, !button.classList.contains("decline-meeting"));
  });

  document.body.addEventListener("htmx:afterSwap", function (evt) {
    if (evt.detail.target && evt.detail.target.id === "mail-content") {
      setTimeout(initEmailExtras, 0);
    }
  });

  window.snoozeEmail = snoozeEmail;
  window.loadSmartReplies = loadSmartReplies;
  window.useSmartReply = useSmartReply;
  window.loadNudgesForEmail = loadNudgesForEmail;
  window.dismissNudge = dismissNudge;
  window.initEmailExtras = initEmailExtras;

  if (document.readyState === "loading") {
    (function(){ var __cb = initMail; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
  } else {
    initMail();
  }

  document.body.addEventListener("htmx:afterSwap", function (evt) {
    if (evt.detail.target && evt.detail.target.id === "main-content") {
      if (document.querySelector(".mail-layout")) {
        initMail();
      }
    }
  });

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
      window.openCompose();
      if (typeof window.loadMailAccounts === "function") window.loadMailAccounts(true);
      var to = document.getElementById("compose-to");
      var sub = document.getElementById("compose-subject");
      if (to) to.value = forward ? "" : (replyAll || senderAddress(from));
      if (sub) sub.value = subject;
      // #3075 — "Reply all" answers the sender and carries the other
      // recipients in Cc. Every value here is a bare address, so the
      // `type=email` validation accepts it and the send API parses it.
      var ccField = document.querySelector('#compose-form input[name="cc"]');
      if (ccField) ccField.value = forward ? "" : replyCc;
      var ccRow = document.querySelector("#compose-form .cc-bcc");
      if (ccRow && replyCc) ccRow.style.display = "flex";
      // #3075 — the reply keeps the original Message-ID so the recipient's
      // client files it in the same conversation.
      var thread = document.getElementById("compose-in-reply-to");
      if (thread) thread.value = forward ? "" : inReplyTo;
    }, true);
  })();

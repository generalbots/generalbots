"use strict";

/* #3483 — compose schedule helpers, split out of 01_compose.js.
 *
 * #3805 — scheduling must never fall through to an immediate send. The old
 * helper appended one hidden `scheduled_at` input per attempt; the composer
 * read the first one, so a corrected time kept the first attempt and "Send
 * now" could still carry it. This module owns the choice instead: the
 * confirmed instant is validated (future, local time) and posted to the
 * scheduled endpoint alone. The immediate send route is never touched here.
 */

var MAIL_SCHEDULE_ENDPOINT = "/api/email/schedule";

var mailScheduleInFlight = false;
var mailScheduleSupported = true;

function mailScheduleT(key, fallback, params) {
  var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  if (text == null) text = key;
  text = String(text);
  Object.keys(params || {}).forEach(function (name) {
    var value = String(params[name]);
    text = text.split("{" + name + "}").join(value);
    text = text.split("{ " + name + " }").join(value);
    text = text.split("{ $" + name + " }").join(value);
  });
  return text;
}

function mailScheduleStatus(message, kind) {
  var region = document.getElementById("compose-status");
  if (region) region.textContent = message || "";
  if (typeof window.showNotification === "function") {
    window.showNotification(message, kind === "error" ? "error" : "success");
  }
}

function mailScheduleFail(key, fallback, params) {
  mailScheduleStatus(mailScheduleT(key, fallback, params), "error");
}

function toggleScheduleMenu() {
  var menu = document.getElementById("schedule-menu");
  if (menu) {
    menu.classList.toggle("show");
  }
}

function mailScheduleTodayValue() {
  var now = new Date();
  var pad = function (value) {
    return value < 10 ? "0" + value : String(value);
  };
  return now.getFullYear() + "-" + pad(now.getMonth() + 1) + "-" + pad(now.getDate());
}

function mailScheduleClearLegacyChoice() {
  var form = document.getElementById("compose-form");
  if (!form || typeof form.querySelectorAll !== "function") return;
  var fields = form.querySelectorAll('input[name="scheduled_at"]');
  for (var i = 0; i < fields.length; i += 1) {
    if (fields[i] && typeof fields[i].remove === "function") fields[i].remove();
  }
}

function openCustomSchedule() {
  if (!mailScheduleSupported) {
    mailScheduleUnavailable();
    return;
  }
  toggleScheduleMenu();
  var today = mailScheduleTodayValue();
  var dateInput = document.getElementById("schedule-date");
  if (dateInput) {
    dateInput.min = today;
    // A new custom choice starts from today's local date. A failed validation
    // never reopens the dialog, so the corrected value stays editable.
    dateInput.value = today;
  }
  var modal = document.getElementById("schedule-modal");
  if (modal && modal.showModal) {
    modal.showModal();
  }
}

function closeScheduleModal() {
  var modal = document.getElementById("schedule-modal");
  if (modal && modal.close) {
    modal.close();
  }
}

function mailScheduleMarkUnavailable() {
  var menu = document.getElementById("schedule-menu");
  if (!menu || typeof menu.querySelectorAll !== "function") return;
  var options = menu.querySelectorAll(".schedule-option");
  for (var i = 0; i < options.length; i += 1) {
    options[i].disabled = true;
    options[i].setAttribute("aria-disabled", "true");
  }
}

function mailScheduleParseInputs() {
  var dateInput = document.getElementById("schedule-date");
  var timeInput = document.getElementById("schedule-time");
  if (!dateInput || !timeInput || !dateInput.value || !timeInput.value) {
    mailScheduleFail("mail-schedule-date-required", "Please select a date and time");
    return null;
  }
  var scheduledDate = new Date(dateInput.value + "T" + timeInput.value);
  if (isNaN(scheduledDate.getTime())) {
    mailScheduleFail("mail-schedule-datetime-invalid", "Please select a valid date and time");
    return null;
  }
  if (scheduledDate.getTime() <= Date.now()) {
    mailScheduleFail("mail-schedule-future-required", "Choose a future date and time");
    return null;
  }
  return scheduledDate;
}

function confirmSchedule() {
  if (!mailScheduleSupported) {
    mailScheduleUnavailable();
    return;
  }
  var scheduledDate = mailScheduleParseInputs();
  if (!scheduledDate) return;
  mailScheduleClearLegacyChoice();
  closeScheduleModal();
  mailScheduleSubmit(scheduledDate);
}

function scheduleSend(option) {
  if (!mailScheduleSupported) {
    mailScheduleUnavailable();
    return;
  }
  var date = new Date();
  switch (option) {
    case "tomorrow-morning":
      date.setDate(date.getDate() + 1);
      date.setHours(8, 0, 0, 0);
      break;
    case "tomorrow-afternoon":
      date.setDate(date.getDate() + 1);
      date.setHours(13, 0, 0, 0);
      break;
    case "monday":
      var daysUntilMonday = (8 - date.getDay()) % 7 || 7;
      date.setDate(date.getDate() + daysUntilMonday);
      date.setHours(8, 0, 0, 0);
      break;
  }
  toggleScheduleMenu();
  if (isNaN(date.getTime()) || date.getTime() <= Date.now()) {
    mailScheduleFail("mail-schedule-future-required", "Choose a future date and time");
    return;
  }
  mailScheduleClearLegacyChoice();
  mailScheduleSubmit(date);
}

function mailScheduleRecipients(chips, name, inputId) {
  if (chips && typeof chips.valueFor === "function") {
    var value = chips.valueFor(name);
    if (value) return value;
  }
  var input = document.getElementById(inputId);
  return input ? String(input.value || "").trim() : "";
}

function mailSchedulePayload(date) {
  if (typeof prepareSubmit === "function") prepareSubmit();
  var chips = window.GBRecipientChips;
  var payload = {
    account_id: typeof currentAccountId === "function" ? currentAccountId() : "",
    to: mailScheduleRecipients(chips, "to", "compose-to"),
    subject: (document.getElementById("compose-subject") || {}).value || "",
    body: (document.getElementById("compose-body-hidden") || {}).value || "",
    is_html: true,
    // #3468/#3469 — the same explicit per-message choices the composer shows.
    track_opens: !!(document.getElementById("compose-track-opens") || {}).checked,
    tracking_disclosure: !!(document.getElementById("compose-tracking-disclosure") || {}).checked,
    notify_opens: !!(document.getElementById("compose-notify-opens") || {}).checked,
    scheduled_at: date.toISOString(),
  };
  var cc = mailScheduleRecipients(chips, "cc", "compose-cc");
  var bcc = mailScheduleRecipients(chips, "bcc", "compose-bcc");
  if (cc.trim()) payload.cc = cc.trim();
  if (bcc.trim()) payload.bcc = bcc.trim();
  var thread = document.getElementById("compose-in-reply-to");
  if (thread && String(thread.value || "").trim()) payload.in_reply_to = String(thread.value).trim();
  return payload;
}

function mailScheduleFetch(url, options) {
  if (typeof mailFetch === "function") return mailFetch(url, options);
  if (typeof fetch === "function") {
    var opts = Object.assign({ credentials: "same-origin" }, options || {});
    return fetch(url, opts);
  }
  return Promise.reject(new Error("offline"));
}

function mailScheduleHeaders(token) {
  if (typeof mailAuthHeaders === "function") return mailAuthHeaders(token);
  var headers = { "Content-Type": "application/json" };
  if (token) headers.Authorization = "Bearer " + token;
  return headers;
}

function mailScheduleInterpret(response) {
  if (!response || typeof response.status !== "number") {
    return { ok: false, detail: "" };
  }
  if (response.ok) return { ok: true };
  // A deployment that does not expose scheduling must say so instead of
  // falling back to an immediate send (#3805, fix order 1).
  if (response.status === 404 || response.status === 405 || response.status === 501) {
    return { unsupported: true };
  }
  if (typeof response.text !== "function") return { ok: false, detail: "" };
  return response.text().then(function (text) {
    var detail = String(text || "").trim();
    if (detail.length > 400 || detail.indexOf("<") !== -1) detail = "";
    return { ok: false, detail: detail };
  }).catch(function () {
    return { ok: false, detail: "" };
  });
}

function mailSchedulePreserveDraft() {
  var drafts = window.GBMailDrafts;
  if (!drafts || typeof drafts.save !== "function") return null;
  try {
    return Promise.resolve(drafts.save(true)).catch(function () {
      return false;
    });
  } catch (error) {
    return null;
  }
}

function mailScheduleUnavailable() {
  mailScheduleSupported = false;
  mailScheduleMarkUnavailable();
  var message = mailScheduleT(
    "mail-schedule-unavailable",
    "Scheduling is unavailable. The message stays in Drafts."
  );
  var preserved = mailSchedulePreserveDraft();
  if (preserved && typeof preserved.then === "function") {
    preserved.then(function () {
      mailScheduleStatus(message, "error");
    });
    return;
  }
  mailScheduleStatus(message, "error");
}

function mailScheduleAccepted(date) {
  if (window.GBMailDrafts && typeof window.GBMailDrafts.forget === "function") {
    window.GBMailDrafts.forget();
  } else if (window.GBMailDrafts && typeof window.GBMailDrafts.clear === "function") {
    window.GBMailDrafts.clear();
  }
  mailScheduleStatus(
    mailScheduleT("mail-schedule-created", "Scheduled for {when}", {
      when: date.toLocaleString(),
    }),
    "success"
  );
  if (typeof closeCompose === "function") closeCompose();
  if (typeof refreshMailList === "function") refreshMailList();
}

function mailScheduleCollectAttachments(payload) {
  if (typeof pendingAttachmentPayload !== "function") return Promise.resolve();
  return pendingAttachmentPayload().then(function (attachments) {
    if (attachments && attachments.length) payload.attachments = attachments;
  });
}

function mailScheduleConnect(accountId, token) {
  if (typeof connectAccountOAuth !== "function") return Promise.resolve(true);
  return connectAccountOAuth(accountId, token);
}

function mailScheduleSubmit(date) {
  if (mailScheduleInFlight) return;
  if (!(date instanceof Date) || isNaN(date.getTime())) {
    mailScheduleFail("mail-schedule-datetime-invalid", "Please select a valid date and time");
    return;
  }
  if (date.getTime() <= Date.now()) {
    mailScheduleFail("mail-schedule-future-required", "Choose a future date and time");
    return;
  }
  var payload = mailSchedulePayload(date);
  if (!payload.account_id) {
    mailScheduleStatus(
      mailScheduleT(
        "mail-ui-no-account",
        "No mail account is selected: set up an account (smtp_server, smtp_port, username, password) in Settings › Mail."
      ),
      "error"
    );
    return;
  }
  if (!payload.to) {
    mailScheduleFail("mail-recipient-required", "Add at least one recipient.");
    return;
  }
  var chips = window.GBRecipientChips;
  if (chips && typeof chips.hasInvalid === "function") {
    var invalid = chips.hasInvalid();
    if (invalid && invalid.length) {
      mailScheduleFail(
        "mail-recipient-fix-invalid",
        "Fix the highlighted address before sending: {address}",
        { address: invalid[0].email }
      );
      return;
    }
  }

  mailScheduleInFlight = true;
  var oauthToken = typeof mailAccessToken === "function" ? mailAccessToken() : "";
  var suiteToken = typeof mailSuiteToken === "function" ? mailSuiteToken() : "";
  Promise.resolve()
    .then(function () {
      return mailScheduleCollectAttachments(payload);
    })
    .then(function () {
      return mailScheduleConnect(payload.account_id, oauthToken);
    })
    .then(function (connected) {
      if (!connected) {
        mailScheduleStatus(
          mailScheduleT(
            "mail-ui-oauth-not-connected",
            "The mail account has no OAuth2 token: reconnect the account in Settings › Mail (auth_mode = oauth2)."
          ),
          "error"
        );
        return { aborted: true };
      }
      return mailScheduleFetch(MAIL_SCHEDULE_ENDPOINT, {
        method: "POST",
        headers: mailScheduleHeaders(suiteToken),
        body: JSON.stringify(payload),
      }).then(mailScheduleInterpret);
    })
    .then(function (outcome) {
      if (!outcome || outcome.aborted) return;
      if (outcome.ok) {
        mailScheduleAccepted(date);
        return;
      }
      if (outcome.unsupported) {
        mailScheduleUnavailable();
        return;
      }
      if (typeof notifySendFailure === "function") {
        notifySendFailure(outcome.detail);
      } else {
        mailScheduleStatus(
          outcome.detail ||
            mailScheduleT(
              "gb-state-error-desc",
              "The request failed. Check your connection and try again."
            ),
          "error"
        );
      }
    })
    .catch(function (error) {
      if (typeof notifyAttachmentFailure === "function") {
        notifyAttachmentFailure(error);
      } else {
        mailScheduleStatus(
          mailScheduleT(
            "gb-state-error-desc",
            "The request failed. Check your connection and try again."
          ),
          "error"
        );
      }
    })
    .then(function () {
      mailScheduleInFlight = false;
    });
}

// A hidden choice left by the previous helper must not survive into a Send now
// (#3805 — one current choice per message).
mailScheduleClearLegacyChoice();

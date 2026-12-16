"use strict";

  if (window.GBAppLifecycle) GBAppLifecycle.begin("mail");
  var selectedEmails = new Set();
  var currentFolder = "inbox";
  // #3815 — one in-flight send per compose instance; cleared by a new compose.
  var composeSendAttempt = null;
  function setComposeSending(sending) {
    var button = document.querySelector && document.querySelector('#compose-form [type="submit"]');
    if (!button) return;
    button.disabled = !!sending;
    if (sending) button.setAttribute("aria-busy", "true");
    else button.removeAttribute("aria-busy");
  }
  function openCompose() {
    composeSendAttempt = null;
    window.__mailComposeOpener = document.activeElement;
    setComposeSending(false);
    var modal = document.getElementById("compose-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
    var status = document.getElementById("compose-status");
    if (status) status.textContent = "";
    // A reply or forward (01c_mail_forward.js) fills these right after this
    // call; clearing first stops the previous draft leaking into the new one.
    resetComposeModel();
    if (window.GBMailDrafts && typeof window.GBMailDrafts.begin === "function") {
      window.GBMailDrafts.begin();
    }
    loadMailAccounts();
  }
  // #3816 — the composer owns one model: fields, chips and pending files. A
  // successful send empties it before the dialog closes, because the close
  // handler snapshots the composer into the local draft store.
  function resetComposeModel() {
    ["compose-to", "compose-cc", "compose-bcc", "compose-subject",
      "compose-in-reply-to", "compose-body-hidden"].forEach(function (id) {
      var field = document.getElementById(id);
      if (field) field.value = "";
    });
    var body = document.getElementById("compose-body");
    if (body) body.innerHTML = "";
    var form = document.getElementById("compose-form");
    if (form) form.removeAttribute("data-draft-id");
    if (window.GBRecipientChips && typeof window.GBRecipientChips.reset === "function") {
      window.GBRecipientChips.reset();
    }
    // #3468/#3485 — tracking and notifications start off, never inherited.
    ["compose-track-opens", "compose-tracking-disclosure", "compose-notify-opens"].forEach(function (id) {
      var input = document.getElementById(id);
      if (input) input.checked = false;
    });
    // #3779 — the pending files and their chips belong to this composer only.
    if (window.GBMailDraftAttachments && typeof window.GBMailDraftAttachments.reset === "function") {
      window.GBMailDraftAttachments.reset();
      return;
    }
    window.__mailPendingAttachments = [];
    var chips = document.getElementById("compose-attachments");
    while (chips && chips.firstChild) chips.removeChild(chips.firstChild);
  }
  function closeCompose() {
    var modal = document.getElementById("compose-modal");
    if (modal && modal.close) modal.close();
  }
  function minimizeCompose() {
    if (window.GBMailDrafts && typeof window.GBMailDrafts.minimize === "function") {
      window.GBMailDrafts.minimize();
      return;
    }
    closeCompose();
  }
  function discardCompose() {
    if (window.GBMailDrafts && typeof window.GBMailDrafts.discard === "function") {
      window.GBMailDrafts.discard();
      return;
    }
    closeCompose();
  }
  function toggleCcBcc() {
    document.querySelectorAll(".cc-bcc").forEach(function (el) {
      el.style.display = el.style.display === "none" ? "flex" : "none";
    });
  }
  // Schedule helpers live in 01b_compose_schedule.js (#3483 split).
  function prepareSubmit() {
    var body = document.getElementById("compose-body");
    var hidden = document.getElementById("compose-body-hidden");
    if (body && hidden) hidden.value = body.innerHTML;
  }
  function formatText(command) {
    var selection = window.getSelection();
    if (selection.rangeCount) {
      var range = selection.getRangeAt(0);
      var tag = command === "bold" ? "strong"
        : command === "italic" ? "em"
          : command === "underline" ? "u" : "";
      if (tag) {
        var el = document.createElement(tag);
        try {
          range.surroundContents(el);
        } catch (e) {
          var contents = range.extractContents();
          el.appendChild(contents);
          range.insertNode(el);
        }
      }
    }
    var body = document.getElementById("compose-body");
    if (body) body.focus();
  }
  // #3675 — the compose toolbar advertises Ctrl+B / Ctrl+I / Ctrl+U; bind the
  // same commands so the aria-keyshortcuts are truthful.
  if (!window.__gbMailFormatKeysBound) {
    window.__gbMailFormatKeysBound = true;
    document.addEventListener("keydown", function (event) {
      if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
      var body = document.getElementById("compose-body");
      if (!body || !(event.target === body || body.contains(event.target))) return;
      if (window.GBKeyboard && !window.GBKeyboard.commandAllowed(event, { dialog: true, editor: true })) return;
      var key = String(event.key || "").toLowerCase();
      var command = key === "b" ? "bold" : key === "i" ? "italic" : key === "u" ? "underline" : "";
      if (!command) return;
      event.preventDefault();
      event.stopPropagation();
      formatText(command);
    });
  }
  function mailT(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }
  function isOAuth2Account(account) {
    if (!account) return false;
    var mode = String(account.auth_mode || "").toLowerCase();
    var provider = String(account.oauth_provider || account.provider || "").toLowerCase();
    return mode === "oauth2" || provider === "zitadel";
  }
  var mailAccountsPromise = null;
  function renderComposeAccounts() {
    var select = document.getElementById("compose-account");
    if (!select) return;
    var accounts = window.MailAccounts || [];
    var previous = select.value;
    while (select.firstChild) select.removeChild(select.firstChild);
    accounts.forEach(function (account) {
      var option = document.createElement("option");
      option.value = String(account.id || "");
      option.textContent = account.display_name
        ? account.display_name + " <" + (account.email || "") + ">"
        : account.email || String(account.id || "");
      select.appendChild(option);
    });
    var chosen = accounts.filter(function (a) { return a.is_primary; })[0] || accounts[0];
    var stillThere = accounts.some(function (a) { return String(a.id || "") === previous; });
    var target = stillThere ? previous : chosen ? String(chosen.id || "") : "";
    if (target) select.value = target;
  }
  function loadMailAccounts(force) {
    if (!force && mailAccountsPromise) return mailAccountsPromise;
    mailAccountsPromise = mailSessionReady().then(function () {
      if (!mailHasSession()) {
        window.MailAccounts = [];
        window.MailOAuthAccountIds = [];
        renderComposeAccounts();
        return [];
      }
      return mailFetch("/api/email/accounts", {
        headers: mailAuthHeaders(mailSuiteToken()),
      })
        .then(function (response) {
          if (!response.ok) throw new Error("accounts request failed");
          return response.json();
        })
        .then(function (result) {
          var list = result && Array.isArray(result.data)
            ? result.data
            : Array.isArray(result) ? result : [];
          window.MailAccounts = list;
          window.MailOAuthAccountIds = list
            .filter(isOAuth2Account)
            .map(function (a) { return String(a.id || ""); });
          renderComposeAccounts();
          return list;
        })
        .catch(function () {
          mailAccountsPromise = null;
          window.MailAccounts = [];
          window.MailOAuthAccountIds = [];
          renderComposeAccounts();
          return [];
        });
    });
    return mailAccountsPromise;
  }
  function currentAccountId() {
    var select = document.getElementById("compose-account");
    if (select && select.value) return select.value;
    var active = document.querySelector(
      ".account-item.active[data-account-id], .account-item.selected[data-account-id]"
    );
    if (active && active.getAttribute("data-account-id")) {
      return active.getAttribute("data-account-id");
    }
    var accounts = window.MailAccounts || [];
    var chosen = accounts.filter(function (a) { return a.is_primary; })[0] || accounts[0];
    return chosen ? String(chosen.id || "") : "";
  }
  function connectAccountOAuth(accountId, token) {
    if (!accountId) return Promise.resolve(true);
    var account = (window.MailAccounts || []).filter(function (a) {
      return String(a.id || "") === String(accountId);
    })[0];
    if (!isOAuth2Account(account)) return Promise.resolve(true);
    if (!token && !mailHasSession()) return Promise.resolve(false);
    return mailFetch("/api/email/accounts/" + encodeURIComponent(accountId) + "/oauth", {
      method: "POST",
      headers: mailAuthHeaders(token),
      body: JSON.stringify(token ? { access_token: token } : {}),
    })
      .then(function (response) { return response.ok; })
      .catch(function () { return false; });
  }
  function mailStatus(message, kind) {
    var region = document.getElementById("compose-status");
    if (region) region.textContent = message || "";
    if (typeof window.showNotification === "function") {
      window.showNotification(message, kind === "error" ? "error" : "success");
    }
  }
  function notifySendFailure(detail) {
    var reason = String(detail || "").trim();
    if (!reason) {
      reason = mailT("gb-state-error-desc", "The request failed. Check your connection and try again.");
    }
    mailStatus(mailT("error-email-send-failed", "Failed to send email: { $message }", {
      message: reason.slice(0, 400),
    }), "error");
  }
  function fileToBase64(file) {
    return new Promise(function (resolve, reject) {
      var reader = new FileReader();
      reader.onload = function () {
        var result = String(reader.result || "");
        resolve(result.indexOf(",") >= 0 ? result.split(",")[1] : "");
      };
      reader.onerror = function () { reject(reader.error || new Error("attachment read failed")); };
      reader.readAsDataURL(file);
    });
  }
  // #3733 — a file selected earlier can become unreadable before Send (removed
  // volume, revoked permission). Name it so the composer can explain which
  // attachment blocked the message instead of dropping every attachment.
  function pendingAttachmentPayload() {
    // #3826 — serialize only the files the active composer instance still
    // owns. A collection left behind by a minimized draft is dropped (and
    // named in the status) instead of travelling to another conversation.
    var files = window.GBMailDraftAttachments &&
      typeof window.GBMailDraftAttachments.claim === "function"
      ? window.GBMailDraftAttachments.claim()
      : Array.isArray(window.__mailPendingAttachments)
        ? window.__mailPendingAttachments.slice()
        : [];
    return Promise.all(files.map(function (file) {
      return fileToBase64(file).then(function (content) {
        var payload = {
          filename: file.name,
          mime: file.type || "application/octet-stream",
          content_base64: content,
        };
        // #3483 — an image the body references with cid: travels inline.
        if (file.__inlineCid) {
          payload.content_id = file.__inlineCid;
          payload.disposition = "inline";
        }
        return payload;
      }, function (cause) {
        var failure = new Error("attachment read failed");
        failure.attachmentName = file && file.name ? String(file.name) : "";
        failure.cause = cause;
        throw failure;
      });
    }));
  }
  function notifyAttachmentFailure(error) {
    var name = error && error.attachmentName ? String(error.attachmentName) : "";
    var message = name
      ? mailT(
        "mail-attachment-unreadable",
        "{name} could not be read. The message was not sent: remove this attachment or select the file again.",
        { name: name },
      )
      : mailT(
        "mail-attachment-unreadable-generic",
        "An attachment could not be read. The message was not sent: remove it or select the file again.",
      );
    mailStatus(message, "error");
  }
  function onComposeSubmit(event) {
    var form = event.target;
    if (!form || form.id !== "compose-form") return;
    event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    // #3815 — the first tap owns this compose instance until it resolves.
    if (composeSendAttempt) return;
    prepareSubmit();
    var accountId = currentAccountId();
    if (!accountId) {
      notifySendFailure(mailT("mail-ui-no-account", "No mail account is selected: set up an account (smtp_server, smtp_port, username, password) in Settings › Mail."));
      return;
    }
    var chips = window.GBRecipientChips;
    if (chips && typeof chips.hasInvalid === "function") {
      var invalid = chips.hasInvalid();
      if (invalid.length) {
        var region = document.getElementById("compose-recipient-status");
        if (region) {
          region.textContent = mailT("mail-recipient-fix-invalid", "Fix the highlighted address before sending: {address}", {
            address: invalid[0].email,
          });
        }
        var field = document.getElementById(invalid[0].field === "to" ? "compose-to" : "compose-" + invalid[0].field);
        if (field) field.focus();
        return;
      }
    }
    var recipientsFor = function (name, inputId) {
      if (chips && typeof chips.valueFor === "function") {
        var value = chips.valueFor(name);
        if (value) return value;
      }
      var input = document.getElementById(inputId);
      return input ? String(input.value || "").trim() : "";
    };
    var toValue = recipientsFor("to", "compose-to");
    if (!toValue) {
      mailStatus(mailT("mail-recipient-required", "Add at least one recipient."), "error");
      return;
    }
    var hiddenBody = document.getElementById("compose-body-hidden");
    var scheduled = form.querySelector('input[name="scheduled_at"]');
    var payload = {
      account_id: accountId,
      to: toValue,
      subject: (document.getElementById("compose-subject") || {}).value || "",
      body: hiddenBody ? hiddenBody.value || "" : "",
      is_html: true,
      // #3468/#3469 — explicit per-message choice, off by default. The server
      // still requires the deployment flag, an HTTPS origin and disclosure.
      track_opens: !!(document.getElementById("compose-track-opens") || {}).checked,
      tracking_disclosure: !!(document.getElementById("compose-tracking-disclosure") || {}).checked,
      notify_opens: !!(document.getElementById("compose-notify-opens") || {}).checked,
    };
    var cc = recipientsFor("cc", "compose-cc");
    var bcc = recipientsFor("bcc", "compose-bcc");
    if (cc.trim()) payload.cc = cc.trim();
    if (bcc.trim()) payload.bcc = bcc.trim();
    if (scheduled && scheduled.value) payload.scheduled_at = scheduled.value;
    var thread = document.getElementById("compose-in-reply-to");
    if (thread && thread.value.trim()) payload.in_reply_to = thread.value.trim();
    var oauthToken = mailAccessToken();
    var suiteToken = mailSuiteToken();
    var attempt = composeSendAttempt = {};
    setComposeSending(true);
    pendingAttachmentPayload()
      .then(function (attachments) {
        if (attachments.length) payload.attachments = attachments;
        return null;
      }, function (error) {
        // #3733 — never send a message stripped of its attachments.
        return { attachmentError: error };
      })
      .then(function (failure) {
        if (failure && failure.attachmentError) {
          notifyAttachmentFailure(failure.attachmentError);
          return { ok: false, reported: true };
        }
        return connectAccountOAuth(accountId, oauthToken).then(function (connected) {
          if (!connected) {
            return {
              ok: false,
              detail: mailT(
                "mail-ui-oauth-not-connected",
                "The mail account has no OAuth2 token: reconnect the account in Settings › Mail (auth_mode = oauth2)."
              ),
            };
          }
          return mailFetch("/api/email/send", {
            method: "POST",
            headers: mailAuthHeaders(suiteToken),
            body: JSON.stringify(payload),
          }).then(function (response) {
            if (response.ok) return { ok: true, detail: "" };
            return response.text().then(function (text) {
              var detail = String(text || "").trim();
              if (detail.length > 400 || detail.indexOf("<") !== -1) detail = "";
              return { ok: false, detail: detail };
            }).catch(function () { return { ok: false, detail: "" }; });
          });
        });
      })
      .then(function (result) {
        // A stale attempt must never edit the newer compose window.
        if (composeSendAttempt !== attempt) return;
        if (!result.ok) {
          if (!result.reported) notifySendFailure(result.detail);
          return;
        }
        if (window.GBMailDrafts && typeof window.GBMailDrafts.forget === "function") {
          window.GBMailDrafts.forget();
        } else if (window.GBMailDrafts && typeof window.GBMailDrafts.clear === "function") {
          window.GBMailDrafts.clear();
        }
        // #3816 — empty the composer before the dialog closes. The close
        // handler snapshots the composer for the local draft store; leaving
        // the sent message in place made "New message" restore it.
        resetComposeModel();
        mailStatus(mailT("mail-sent", "Email sent"), "success");
        // #3298 — a spooled message is accepted, not failed. Refresh the outbox
        // strip so a message the relay could not take shows its waiting time
        // instead of disappearing behind "Email sent".
        if (window.GBMailQueue && typeof window.GBMailQueue.refresh === "function") {
          window.GBMailQueue.refresh();
        }
        closeCompose();
        if (typeof refreshMailList === "function") refreshMailList();
      })
      .catch(function () { if (composeSendAttempt === attempt) notifySendFailure(); })
      // Failure releases the guard and keeps the content so it can be resent.
      .finally(function () {
        if (composeSendAttempt === attempt) { composeSendAttempt = null; setComposeSending(false); }
      });
  }
  // The mail fragment is re-injected every time the app opens, which re-runs
  // this module; without the guard the document kept one submit listener per
  // open and one Send click posted the message 3 times.
  if (!window.__mailComposeSubmitBound) {
    window.__mailComposeSubmitBound = true;
    document.addEventListener("submit", onComposeSubmit, true);
  }
  window.loadMailAccounts = loadMailAccounts;
  window.connectAccountOAuth = connectAccountOAuth;
  window.getSelectedMailAccountId = currentAccountId;
  window.isMailOAuth2Account = isOAuth2Account;
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () { loadMailAccounts(); });
  } else {
    loadMailAccounts();
  }

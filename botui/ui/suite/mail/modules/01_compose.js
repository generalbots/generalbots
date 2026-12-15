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
    setComposeSending(false);
    var modal = document.getElementById("compose-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
    var status = document.getElementById("compose-status");
    if (status) status.textContent = "";
    // A reply or forward fills these right after this call; clearing first
    // stops the previous draft's body/recipient from leaking into the new one.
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
  // #3827 — Forward used to keep only the subject and discard the selected
  // message. Build the quote in the composer itself so the same text reaches
  // the saved draft and the outgoing request. The capture listener below
  // claims Forward before the legacy reply/forward handler in
  // 05_init_extras.js can reopen the composer and clear the body again.
  function forwardHasClass(node, name) {
    return !!node && (" " + String(node.className || "") + " ").indexOf(" " + name + " ") >= 0;
  }
  function forwardFindClass(root, name) {
    if (!root) return null;
    if (forwardHasClass(root, name)) return root;
    var children = root.children || [];
    for (var i = 0; i < children.length; i += 1) {
      var found = forwardFindClass(children[i], name);
      if (found) return found;
    }
    return null;
  }
  function forwardFindTag(root, tag) {
    if (!root) return null;
    if (String(root.tagName || "").toLowerCase() === tag) return root;
    var children = root.children || [];
    for (var i = 0; i < children.length; i += 1) {
      var found = forwardFindTag(children[i], tag);
      if (found) return found;
    }
    return null;
  }
  function forwardReadableText(node) {
    if (!node) return "";
    var text = node.innerText;
    if (text == null) text = node.textContent;
    return String(text == null ? "" : text).replace(/\u00a0/g, " ");
  }
  function forwardEscape(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }
  function forwardTextFromMarkup(markup) {
    return String(markup == null ? "" : markup)
      .replace(/<br\s*\/?>/gi, "\n")
      .replace(/<\/(?:p|div|li|tr|h[1-6]|blockquote|pre)>/gi, "\n")
      .replace(/<[^>]*>/g, "")
      .replace(/&nbsp;/gi, " ")
      .replace(/&lt;/gi, "<")
      .replace(/&gt;/gi, ">")
      .replace(/&quot;/gi, '"')
      .replace(/&#39;/gi, "'")
      .replace(/&amp;/gi, "&")
      .replace(/\n{3,}/g, "\n\n")
      .replace(/^\s+|\s+$/g, "");
  }
  // Plain text is quoted as text: a message that literally contains `<b>` or
  // `<img>` must not turn into markup inside the composer. Formatted bodies
  // take the sanitizer path in forwardQuoteHtml instead.
  function forwardPlainHtml(text) {
    var value = String(text == null ? "" : text).replace(/\r\n?/g, "\n");
    return forwardEscape(value).replace(/\n/g, "<br>");
  }
  // The quote starts with the reader's visible text. Formatted bodies are
  // passed through the Mail sanitizer so links/emphasis survive; if the tiny
  // offline sanitizer only knows how to escape (no GBSanitize available), fall
  // back to the readable text instead of showing literal tags. A body that is
  // only whitespace is an empty original, not a blank quote.
  function forwardQuoteHtml(message) {
    var body = forwardFindClass(message, "mail-body")
      || forwardFindClass(message, "mail-body-plain");
    if (!body) return "";
    var rawHtml = String(body.innerHTML || "");
    var plain = forwardHasClass(body, "mail-body-plain");
    var text = forwardReadableText(body);
    if (!plain && rawHtml && /<[a-z][\s\S]*>/i.test(rawHtml)
        && window.GBMailSanitize && typeof window.GBMailSanitize.html === "function") {
      var clean = window.GBMailSanitize.html(rawHtml);
      if (/<[a-z][\s\S]*>/i.test(clean)) return clean;
      if (!text.trim()) text = forwardTextFromMarkup(rawHtml);
    } else if (!text.trim()) {
      text = forwardTextFromMarkup(rawHtml);
    }
    return text.trim() ? forwardPlainHtml(text) : "";
  }
  function forwardMessageFor(button) {
    var node = button;
    while (node) {
      if (forwardHasClass(node, "thread-message")
          || forwardHasClass(node, "mail-content-view")) {
        return node;
      }
      node = node.parentNode;
    }
    var content = document.getElementById("mail-content");
    return forwardFindClass(content, "is-active-message") || content || null;
  }
  function forwardButtonFor(target) {
    var node = target;
    while (node) {
      if (node.getAttribute && node.getAttribute("data-forward-from") !== null) return node;
      node = node.parentNode;
    }
    return null;
  }
  function forwardSubjectValue(subject) {
    var text = String(subject == null ? "" : subject).trim();
    var prefix = String(mailT("mail-forward-subject-prefix", "Fwd: "));
    // Match the server's normalisation set plus the prefix of the active
    // catalog, so forwarding a forward (Fwd:/FW:/AW:/SV: or localized) does
    // not stack a second marker on the subject.
    var already = /^(?:fwd|fw|aw|sv)\s*:/i.test(text);
    var local = prefix.trim().toLowerCase();
    if (!already && local && text.toLowerCase().indexOf(local) === 0) already = true;
    if (already) return text;
    return prefix + text;
  }
  function forwardLooksLikeDate(value) {
    var text = String(value == null ? "" : value).trim();
    if (!text || text.length > 80 || /\n/.test(text)) return false;
    return /\b(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\b/i.test(text)
      || /\b\d{4}-\d{2}-\d{2}\b/.test(text)
      || /\b\d{1,2}:\d{2}\b/.test(text);
  }
  // The thread renderer marks the date with .thread-date; the single-message
  // pane only uses .text-sm/.text-gray, so keep looking outside the body.
  function forwardFindDate(root) {
    if (!root || forwardHasClass(root, "mail-body")
        || forwardHasClass(root, "mail-body-plain")) {
      return "";
    }
    if (forwardHasClass(root, "thread-date")) {
      var own = forwardReadableText(root).trim();
      if (own) return own;
    }
    var children = root.children || [];
    for (var i = 0; i < children.length; i += 1) {
      var found = forwardFindDate(children[i]);
      if (found) return found;
    }
    var text = forwardReadableText(root).trim();
    return forwardLooksLikeDate(text) ? text : "";
  }
  function forwardMeta(button, message) {
    var from = forwardReadableText(forwardFindClass(message, "thread-from")).trim();
    if (!from) from = String((button && button.getAttribute("data-forward-from")) || "").trim();
    var date = forwardFindDate(message);
    var subject = String((button && button.getAttribute("data-forward-subject")) || "").trim();
    if (!subject) {
      var heading = forwardFindTag(message, "h2");
      subject = forwardReadableText(heading).trim();
    }
    return { from: from, date: date, subject: subject };
  }
  function openForwardFrom(button) {
    if (!button) return false;
    var message = forwardMessageFor(button);
    var meta = forwardMeta(button, message);
    openCompose();
    if (typeof window.loadMailAccounts === "function") window.loadMailAccounts(true);
    // #3024/#3827 — a forward starts with empty recipients and never carries
    // a previous draft's files; openCompose/resetComposeModel guarantee both.
    if (window.GBRecipientChips && typeof window.GBRecipientChips.setValues === "function") {
      window.GBRecipientChips.setValues({ to: "", cc: "", bcc: "" });
    }
    var subject = document.getElementById("compose-subject");
    if (subject) subject.value = forwardSubjectValue(meta.subject);
    var thread = document.getElementById("compose-in-reply-to");
    if (thread) thread.value = "";
    var editor = document.getElementById("compose-body");
    if (!editor) return true;
    var lines = [
      '<p class="mail-forward-heading">'
        + forwardEscape(mailT("mail-forwarded-message", "Forwarded message")) + "</p>",
    ];
    var facts = [];
    if (meta.from) facts.push(mailT("mail-forward-from", "From: {value}", { value: meta.from }));
    if (meta.date) facts.push(mailT("mail-forward-date", "Date: {value}", { value: meta.date }));
    if (meta.subject) facts.push(mailT("mail-forward-subject", "Subject: {value}", { value: meta.subject }));
    if (facts.length) {
      lines.push('<p class="mail-forward-meta">' + facts.map(forwardEscape).join("<br>") + "</p>");
    }
    var quoted = forwardQuoteHtml(message);
    lines.push(quoted
      ? '<blockquote class="mail-forward-quote">' + quoted + "</blockquote>"
      : '<blockquote class="mail-forward-quote" data-mail-forward-empty="1">'
        + forwardEscape(mailT("mail-forward-empty", "The original message has no text body."))
        + "</blockquote>");
    // Keep an empty paragraph above the quote so the caret starts where a
    // short note belongs and the quoted message can be edited or removed.
    var existing = String(editor.innerHTML || "");
    editor.innerHTML = (existing.trim() ? existing : "<p><br></p>")
      + '<div class="mail-forwarded">' + lines.join("") + "</div>";
    if (editor.focus) editor.focus();
    var block = forwardFindClass(editor, "mail-forwarded");
    if (block && typeof document.createRange === "function"
        && typeof window.getSelection === "function") {
      try {
        var range = document.createRange();
        range.setStartBefore(block);
        range.collapse(true);
        var selection = window.getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
      } catch (error) {
        console.debug("[gb-mail] forward caret placement skipped", error);
      }
    }
    if (typeof editor.dispatchEvent === "function" && typeof window.Event === "function") {
      editor.dispatchEvent(new window.Event("input", { bubbles: true }));
    }
    return true;
  }
  if (!window.__mailForwardClickBound && document.addEventListener) {
    window.__mailForwardClickBound = true;
    document.addEventListener("click", function (event) {
      var button = forwardButtonFor(event && event.target);
      if (!button) return;
      event.preventDefault();
      // The legacy handler runs in the same capture phase. Claim this Forward
      // so it cannot call openCompose() afterwards and empty the quote.
      if (typeof event.stopImmediatePropagation === "function") {
        event.stopImmediatePropagation();
      }
      if (typeof event.stopPropagation === "function") event.stopPropagation();
      openForwardFrom(button);
    }, true);
  }
  window.GBMailForward = {
    open: openForwardFrom,
    subject: forwardSubjectValue,
  };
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
    if (body && hidden) {
      hidden.value = body.innerHTML;
    }
  }
  function formatText(command) {
    var selection = window.getSelection();
    if (selection.rangeCount) {
      var range = selection.getRangeAt(0);
      var tag = "";
      if (command === "bold") tag = "strong";
      else if (command === "italic") tag = "em";
      else if (command === "underline") tag = "u";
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
    if (body) {
      body.focus();
    }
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
    return typeof window.gbT === "function"
      ? window.gbT(key, fallback, params)
      : fallback;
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

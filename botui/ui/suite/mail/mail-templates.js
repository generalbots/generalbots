"use strict";

(function () {
  function inject(slotId, html) {
    var slot = document.getElementById(slotId);
    if (slot) {
      slot.innerHTML = html;
    } else {
      console.warn("mail-templates: missing slot " + slotId);
    }
  }

  function escapeHtml(value) {
    if (window.GBShared && window.GBShared.html) return window.GBShared.html.escape(value);
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }


  // HTMX keeps the previous content on a failed swap. On the initial
  // inbox request that would leave the loading spinner up indefinitely.
  // #4153 — this module loads before mail-layout.js creates #mail-list, so
  // capture the element at load time never worked. Listen on the document
  // and resolve the target when the request happens; a reopened window and
  // a restored fragment get the same guard without a load-order race.
  if (!window.__gbMailSwapGuard) {
    window.__gbMailSwapGuard = true;
    document.addEventListener("htmx:beforeSwap", function (event) {
      var detail = event.detail;
      if (!detail || !detail.target || detail.target.id !== "mail-list" || !detail.xhr) return;
      var mailList = detail.target;
      if (!window.gbStates) return;
      if (detail.xhr.status === 401) {
        while (mailList.firstChild) mailList.removeChild(mailList.firstChild);
        window.gbStates.empty(mailList, {
          icon: "inbox",
          titleKey: "mail-inbox", titleFallback: "Inbox",
          descKey: "auth-sign-in-to-account", descFallback: "Sign in to your General Bots account",
          actionKey: "auth-sign-in-link", actionFallback: "Sign in",
          actionHref: (window.GB_LOGIN_URL || "/login") +
            "?redirect=" + encodeURIComponent(window.location.origin + "/mail")
        });
      } else if (detail.xhr.status >= 400 &&
          mailList.querySelector('.loading-state, [data-gb-states-block="loading"]')) {
        while (mailList.firstChild) mailList.removeChild(mailList.firstChild);
        window.gbStates.error(mailList, { retry: function () {
          window.htmx.ajax("GET", "/api/ui/email/list?folder=inbox",
            { target: mailList, swap: "innerHTML" });
        } });
      }
    });
  }

  var composeForm = [
    // #4141 — the close action lives in a header outside the scrolling form,
    // so a tall draft can never push it out of the viewport.
    '<div class="compose-header">',
    '  <h2 class="compose-title" id="compose-title" data-i18n="mail-new-message">New Message</h2>',
    '  <button type="button" class="icon-btn compose-close" onclick="requestCloseCompose()" title="Close" aria-label="Close"',
    '          data-i18n-title="action-close" data-i18n-aria-label="action-close">',
    '    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>',
    '  </button>',
    '</div>',
    '<form id="compose-form" class="compose-form" data-draft-id="" novalidate>',
    '  <select id="compose-account" name="account_id" class="compose-input"',
    '          aria-label="Account" data-i18n-aria-label="mail-dialog-account-name"></select>',
    '  <div class="compose-row">',
    '    <div class="recipient-field">',
    '      <div class="recipient-chips" id="compose-to-chips" role="list" aria-label="To" data-i18n-aria-label="mail-to"></div>',
    '      <input type="text" name="to" id="compose-to" class="compose-input" placeholder="To" data-i18n-placeholder="mail-placeholder-recipients" autocomplete="off" autofocus required />',
    '    </div>',
    '    <button type="button" class="btn-link" onclick="toggleCcBcc()" data-i18n="mail-cc-bcc">Cc/Bcc</button>',
    '  </div>',
    '  <div class="cc-bcc" style="display:none;">',
    '    <div class="recipient-field">',
    '      <div class="recipient-chips" id="compose-cc-chips" role="list" aria-label="Cc" data-i18n-aria-label="mail-cc"></div>',
    '      <input type="text" name="cc" id="compose-cc" class="compose-input" placeholder="Cc" data-i18n-placeholder="mail-cc" autocomplete="off" />',
    '    </div>',
    '    <div class="recipient-field">',
    '      <div class="recipient-chips" id="compose-bcc-chips" role="list" aria-label="Bcc" data-i18n-aria-label="mail-bcc"></div>',
    '      <input type="text" name="bcc" id="compose-bcc" class="compose-input" placeholder="Bcc" data-i18n-placeholder="mail-bcc" autocomplete="off" />',
    '    </div>',
    '  </div>',
    '  <div id="compose-recipient-status" class="recipient-status" role="status" aria-live="polite"></div>',
    '  <input type="text" name="subject" id="compose-subject" class="compose-input" placeholder="Subject" data-i18n-placeholder="mail-placeholder-subject" />',
    '  <div class="compose-toolbar">',
    '    <button type="button" class="btn-icon" data-gb-command="mail.bold" aria-keyshortcuts="Control+B" aria-pressed="false" onclick="formatText(\'bold\')" data-i18n-title="command-bold" data-i18n-aria-label="command-bold"><b>B</b></button>',
    '    <button type="button" class="btn-icon" data-gb-command="mail.italic" aria-keyshortcuts="Control+I" aria-pressed="false" onclick="formatText(\'italic\')" data-i18n-title="command-italic" data-i18n-aria-label="command-italic"><i>I</i></button>',
    '    <button type="button" class="btn-icon" data-gb-command="mail.underline" aria-keyshortcuts="Control+U" aria-pressed="false" onclick="formatText(\'underline\')" data-i18n-title="command-underline" data-i18n-aria-label="command-underline"><u>U</u></button>',
    '    <button type="button" class="btn-icon" data-gb-command="mail.insert-link" onclick="insertLink()" title="Link" aria-label="Insert link" data-i18n-title="mail-command-insert-link" data-i18n-aria-label="mail-command-insert-link">&#128279;</button>',
    '    <button type="button" class="btn-icon" data-gb-command="mail.insert-image" onclick="insertImage()" title="Image" aria-label="Insert image" data-i18n-title="mail-command-insert-image" data-i18n-aria-label="mail-command-insert-image">&#128247;</button>',
    '    <button type="button" class="btn-icon" data-gb-command="mail.attach" onclick="attachFile()" title="Attach" aria-label="Attach file" data-i18n-title="mail-command-attach" data-i18n-aria-label="mail-command-attach">&#128206;</button>',
    '    <button type="button" class="btn-icon" data-gb-command="mail.insert-signature" onclick="insertSignature()" title="Signature" aria-label="Insert signature" data-i18n-title="mail-command-insert-signature" data-i18n-aria-label="mail-command-insert-signature">&#9993;</button>',
    '    <button type="button" class="btn-icon" data-gb-command="mail.insert-template" onclick="openTemplates()" title="Templates" aria-label="Insert template" data-i18n-title="mail-command-insert-template" data-i18n-aria-label="mail-command-insert-template">&#128196;</button>',
    '    <div class="schedule-wrap">',
    '      <button type="button" class="btn-icon" onclick="toggleScheduleMenu()" title="Schedule" aria-label="Schedule" data-i18n-title="mail-dialog-schedule-action" data-i18n-aria-label="mail-dialog-schedule-action">&#128197;</button>',
    '      <div id="schedule-menu" class="schedule-menu">',
    '        <button type="button" onclick="scheduleSend(\'tomorrow-morning\')">Tomorrow 8am</button>',
    '        <button type="button" onclick="scheduleSend(\'tomorrow-afternoon\')">Tomorrow 1pm</button>',
    '        <button type="button" onclick="scheduleSend(\'monday\')">Next Monday</button>',
    '        <button type="button" onclick="openCustomSchedule()">Custom date…</button>',
    '      </div>',
    '    </div>',
    '  </div>',
    '  <div class="compose-tone" id="compose-tone-bar" hidden>',
    '    <label for="compose-tone" data-i18n="mail-tone-label">Tone</label>',
    '    <select id="compose-tone" class="compose-tone-select">',
    '      <option value="neutral" data-i18n="mail-tone-neutral">Neutral</option>',
    '      <option value="warm" data-i18n="mail-tone-warm">Warm</option>',
    '      <option value="concise" data-i18n="mail-tone-concise">Concise</option>',
    '      <option value="formal" data-i18n="mail-tone-formal">Formal</option>',
    '      <option value="firm" data-i18n="mail-tone-firm">Firm</option>',
    '    </select>',
    '    <button type="button" class="btn-secondary" onclick="MailTone.review()" data-i18n="mail-tone-review">Review rewrite</button>',
    '    <span class="compose-tone-hint" data-i18n="mail-tone-hint">Nothing changes until you apply it.</span>',
    '  </div>',
    '  <div id="compose-body" class="compose-body" contenteditable="true"',
    '       data-placeholder="Write your message…"></div>',
    '  <input type="hidden" name="body" id="compose-body-hidden" />',
    '  <input type="hidden" name="in_reply_to" id="compose-in-reply-to" />',
    '  <div id="compose-attachments" class="compose-attachments"></div>',
    '  <div id="compose-status" class="compose-status" role="status" aria-live="polite"></div>',
    '  <div id="compose-draft-state" class="compose-draft-state" role="status" aria-live="polite"></div>',
    '  <div class="compose-options">',
    '    <label class="option-checkbox"><input type="checkbox" name="track_opens" id="compose-track-opens" disabled /> <span data-i18n="mail-track-opens-optional">Track possible opens (optional)</span></label>',
    '    <label class="option-checkbox"><input type="checkbox" name="tracking_disclosure" id="compose-tracking-disclosure" disabled /> <span data-i18n="mail-tracking-disclosure">I understand an image load is only an estimate and may be blocked.</span></label>',
    '    <label class="option-checkbox"><input type="checkbox" name="notify_opens" id="compose-notify-opens" disabled /> <span data-i18n="mail-notify-opens">Notify me about a possible open</span></label>',
    '    <label class="option-checkbox"><input type="checkbox" id="compose-inline-completion" /> <span data-i18n="mail-inline-completion">Suggest next words</span></label>',
    '  </div>',
    '  <div class="compose-actions">',
    '    <button type="submit" class="btn-primary" onclick="prepareSubmit()" data-i18n="mail-send">Send</button>',
    '    <button type="button" class="btn-secondary" onclick="saveDraft()" data-i18n="mail-save-draft">Save Draft</button>',
    '    <button type="button" class="btn-secondary" onclick="minimizeCompose()" data-i18n="mail-compose-minimize">Minimize</button>',
    '    <button type="button" class="btn-secondary" onclick="discardCompose()" data-i18n="mail-discard">Discard</button>',
    '  </div>',
    '</form>',
  ].join("\n");

  inject("mailTplSlot2", composeForm);

  var addAccountForm = [
    '<form id="account-form" class="account-form" method="post">',
    '  <p class="account-hint" data-i18n="mail-account-setup-hint">Use the mailbox address and the incoming/outgoing server names from your provider. Nothing is saved until the connection is tested.</p>',
    '  <div class="form-group">',
    '    <label>Display name</label>',
    '    <input type="text" name="display_name" id="account-display-name" placeholder="Jane Doe" required />',
    '  </div>',
    '  <div class="form-group">',
    '    <label>Email address</label>',
    '    <input type="email" name="email" id="account-email" placeholder="you@example.com" data-i18n-placeholder="mail-placeholder-email" required />',
    '  </div>',
    '  <div class="form-group">',
    '    <label>Password / app password</label>',
    '    <input type="password" name="password" id="account-password" placeholder="••••••••" data-i18n-placeholder="mail-placeholder-password" required />',
    '  </div>',
    '  <div class="form-group">',
    '    <label>IMAP server</label>',
    '    <input type="text" name="imap_server" id="account-imap" placeholder="imap.example.com" data-i18n-placeholder="mail-placeholder-imap-server" required />',
    '  </div>',
    '  <div class="form-row">',
    '    <div class="form-group">',
    '      <label>IMAP port</label>',
    '      <input type="number" name="imap_port" id="account-imap-port" value="993" min="1" max="65535" required />',
    '    </div>',
    '    <div class="form-group">',
    '      <label>SMTP server</label>',
    '      <input type="text" name="smtp_server" id="account-smtp" placeholder="smtp.example.com" data-i18n-placeholder="mail-placeholder-smtp-server" required />',
    '    </div>',
    '    <div class="form-group">',
    '      <label>SMTP port</label>',
    '      <input type="number" name="smtp_port" id="account-smtp-port" value="587" min="1" max="65535" required />',
    '    </div>',
    '  </div>',
    '  <div class="form-group">',
    '    <label>Username (if different from email)</label>',
    '    <input type="text" name="username" id="account-username" placeholder="Same as email by default" />',
    '  </div>',
    '  <label class="checkbox-label">',
    '    <input type="checkbox" name="is_primary" id="account-primary" />',
    '    <span>Set as primary account</span>',
    '  </label>',
    '  <div class="oauth-connect">',
    '    <p class="oauth-hint">Microsoft 365, Outlook.com and Gmail sign in through the provider. Fill in the email address above, then choose the provider.</p>',
    '    <div class="oauth-buttons">',
    '      <button type="button" class="btn-secondary" data-provider="microsoft" onclick="connectMailProvider(\'microsoft\')">Connect Microsoft 365</button>',
    '      <button type="button" class="btn-secondary" data-provider="google" onclick="connectMailProvider(\'google\')">Connect Google</button>',
    '    </div>',
    '  </div>',
    '  <div class="modal-footer">',
    '    <button type="button" class="btn-secondary" onclick="closeAddAccount()">Cancel</button>',
    '    <button type="submit" class="btn-primary" onclick="saveAccount(event)">Add Account</button>',
    '  </div>',
    '</form>',
  ].join("\n");

  inject("mailTplSlot3", addAccountForm);

  var accountFormEl = document.getElementById("account-form");
  if (accountFormEl) {
    accountFormEl.addEventListener("submit", function (e) {
      e.preventDefault();
      var payload = {
        display_name: (document.getElementById("account-display-name") || {}).value || "",
        email: (document.getElementById("account-email") || {}).value || "",
        password: (document.getElementById("account-password") || {}).value || "",
        imap_server: (document.getElementById("account-imap") || {}).value || "",
        imap_port: parseInt((document.getElementById("account-imap-port") || {}).value || "993", 10),
        smtp_server: (document.getElementById("account-smtp") || {}).value || "",
        smtp_port: parseInt((document.getElementById("account-smtp-port") || {}).value || "587", 10),
        username:
          (document.getElementById("account-username") || {}).value ||
          (document.getElementById("account-email") || {}).value ||
          "",
        is_primary: !!(document.getElementById("account-primary") || {}).checked,
      };

      fetch("/api/email/accounts/add", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      })
        .then(function (r) {
          return r.json().then(function (data) {
            return { ok: r.ok, data: data };
          });
        })
        .then(function (res) {
          if (res.ok && res.data && (res.data.success || res.data.data)) {
            if (typeof window.showNotification === "function") {
              window.showNotification("Email account added", "success");
            }
            closeAddAccount();
            var list = document.getElementById("mail-list");
            if (list && typeof htmx !== "undefined") {
              htmx.trigger(document.querySelector('.nav-item[data-folder="unified"]'), "click");
            }
          } else {
            throw new Error((res.data && res.data.message) || "Failed to add account");
          }
        })
        .catch(function (err) {
          if (typeof window.showNotification === "function") {
            window.showNotification("Add account error: " + err.message, "error");
          }
        });
    });
  }

  window.connectMailProvider = function (provider) {
    var email =
      ((document.getElementById("account-email") || {}).value || "").trim();
    if (!email) {
      if (typeof window.showNotification === "function") {
        window.showNotification(
          "Enter the mailbox address before connecting a provider",
          "error"
        );
      }
      return;
    }

    fetch("/api/email/oauth/start", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ provider: provider, email: email }),
    })
      .then(function (r) {
        return r.json().then(function (data) {
          return { ok: r.ok, data: data };
        });
      })
      .then(function (res) {
        var url = res.data && res.data.data && res.data.data.url;
        if (res.ok && url) {
          window.location.href = url;
          return;
        }
        throw new Error((res.data && res.data.message) || "Failed to start the provider sign-in");
      })
      .catch(function (err) {
        if (typeof window.showNotification === "function") {
          window.showNotification("Sign-in error: " + err.message, "error");
        }
      });
  };

  if (window.GBAppLifecycle) GBAppLifecycle.end("mail");
})();

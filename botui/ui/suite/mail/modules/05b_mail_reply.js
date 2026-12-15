/* #3887 — shared Reply initialization for the ordinary button and Smart Reply.
 *
 * A suggestion used to open Compose with only the body text; To, Subject and
 * In-Reply-To stayed empty. Both entry points now capture the same message
 * snapshot (sender, subject, thread reference and sending account) and bind it
 * once through openCompose(). A suggestion chip keeps the snapshot it was
 * rendered for and refuses to touch the editor when the open message changed.
 */
"use strict";

(function () {
  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function senderAddress(raw) {
    var value = String(raw || "").trim();
    var match = value.match(/<([^>]+)>/);
    return match ? match[1].trim() : value;
  }

  function findView(node) {
    var current = node || null;
    while (current) {
      var classes = " " + String(current.className || "") + " ";
      if (classes.indexOf(" mail-content-view ") !== -1) return current;
      current = current.parentNode || null;
    }
    return null;
  }

  function currentView() {
    if (typeof document.querySelector !== "function") return null;
    return document.querySelector("#mail-content .mail-content-view") ||
      document.querySelector(".mail-content-view");
  }

  function replyButton(view) {
    if (!view || typeof view.querySelector !== "function") return null;
    return view.querySelector("button[data-reply-from]") ||
      view.querySelector("[data-reply-from]");
  }

  function attrsFromButton(button) {
    var from = button && button.getAttribute ? (button.getAttribute("data-reply-from") || "") : "";
    var replyAll = button && button.getAttribute ? (button.getAttribute("data-reply-to") || "") : "";
    return {
      from: from,
      to: replyAll || senderAddress(from),
      cc: button && button.getAttribute ? (button.getAttribute("data-reply-cc") || "") : "",
      subject: button && button.getAttribute ? (button.getAttribute("data-reply-subject") || "") : "",
      inReplyTo: button && button.getAttribute ? (button.getAttribute("data-in-reply-to") || "") : "",
    };
  }

  function viewSignature(view) {
    if (!view) return "";
    var subject = typeof view.querySelector === "function" ? view.querySelector("h2") : null;
    var body = typeof view.querySelector === "function" ? view.querySelector(".mail-body") : null;
    return [
      subject ? (subject.textContent || "") : "",
      body ? (body.textContent || "") : "",
    ].join("\u0000");
  }

  function localPartName(value) {
    var raw = String(value || "").trim();
    if (!raw) return "";
    if (raw.indexOf("@") !== -1) raw = raw.split("@")[0];
    return raw.split(/[._-]+/).filter(Boolean).map(function (part) {
      return part.charAt(0).toUpperCase() + part.slice(1);
    }).join(" ");
  }

  function displayName(raw, view) {
    var value = String(raw || "").trim();
    var match = value.match(/^([^<]*?)<([^>]+)>$/);
    if (match && match[1].trim()) return match[1].trim();
    if (match) value = match[2].trim();
    var threadFrom = view && typeof view.querySelector === "function"
      ? view.querySelector(".thread-from") : null;
    var label = threadFrom && threadFrom.textContent ? threadFrom.textContent.trim() : "";
    if (label && label.indexOf("@") === -1) return label;
    return localPartName(value) || label || value;
  }

  function currentAccountId() {
    if (typeof window.currentAccountId === "function") {
      var id = window.currentAccountId();
      if (id) return String(id);
    }
    var select = document.getElementById("compose-account");
    if (select && select.value) return String(select.value);
    var accounts = window.MailAccounts || [];
    var chosen = accounts.filter(function (account) { return account && account.is_primary; })[0] ||
      accounts[0];
    return chosen && chosen.id ? String(chosen.id) : "";
  }

  function sourceFromView(view, emailId, container) {
    if (!view) return null;
    var button = replyButton(view);
    if (!button) return null;
    var attrs = attrsFromButton(button);
    return {
      view: view,
      container: container || null,
      emailId: emailId || (view.getAttribute ? (view.getAttribute("data-email-id") || "") : ""),
      from: attrs.from,
      to: attrs.to,
      cc: attrs.cc,
      subject: attrs.subject,
      inReplyTo: attrs.inReplyTo,
      accountId: currentAccountId(),
      signature: viewSignature(view),
      senderName: displayName(attrs.from, view),
    };
  }

  function sourceFromContainer(container) {
    if (!container) return null;
    var view = findView(container) || currentView();
    var id = String(container.id || "").replace(/^smart-reply-/, "");
    return sourceFromView(view, id, container);
  }

  function sourceFromButton(button) {
    if (!button) return null;
    var view = findView(button) || currentView();
    return sourceFromView(view, view && view.getAttribute ? (view.getAttribute("data-email-id") || "") : "", null);
  }

  function isCurrent(source) {
    if (!source || !source.view) return false;
    if (source.view.isConnected === false) return false;
    var live = currentView();
    if (live && live !== source.view) return false;
    if (!live && findView(source.container) === null && source.container &&
        source.container.parentNode == null && source.view.parentNode == null) return false;
    var button = replyButton(source.view);
    if (!button) return false;
    var attrs = attrsFromButton(button);
    if (attrs.from !== source.from || attrs.subject !== source.subject ||
        attrs.inReplyTo !== source.inReplyTo) return false;
    if (viewSignature(source.view) !== source.signature) return false;
    if (source.emailId) {
      var currentContainer = document.getElementById("smart-reply-" + source.emailId);
      if (currentContainer && source.container && currentContainer !== source.container) return false;
    }
    return true;
  }

  function applyAccount(accountId) {
    if (!accountId) return;
    var select = document.getElementById("compose-account");
    if (select) select.value = String(accountId);
  }

  function begin(source, options) {
    var opts = options || {};
    if (typeof window.openCompose === "function") window.openCompose();
    else {
      var modal = document.getElementById("compose-modal");
      if (modal && modal.showModal) modal.showModal();
    }
    var accountId = opts.accountId || (source && source.accountId) || "";
    var accounts = null;
    if (typeof window.loadMailAccounts === "function") {
      accounts = window.loadMailAccounts(true);
    }
    var subject = document.getElementById("compose-subject");
    var toValue = source ? (source.to || source.from || "") : "";
    var ccValue = source ? (source.cc || "") : "";
    if (window.GBRecipientChips && typeof window.GBRecipientChips.setValues === "function") {
      window.GBRecipientChips.setValues({ to: toValue, cc: ccValue, bcc: "" });
    } else {
      var to = document.getElementById("compose-to");
      if (to) to.value = toValue;
      var ccField = document.querySelector('#compose-form input[name="cc"]');
      if (ccField) ccField.value = ccValue;
    }
    if (subject && source) subject.value = source.subject || "";
    var thread = document.getElementById("compose-in-reply-to");
    if (thread && source) thread.value = source.inReplyTo || "";
    var ccRow = document.querySelector("#compose-form .cc-bcc");
    if (ccRow && source && source.cc) ccRow.style.display = "flex";
    if (accountId) {
      applyAccount(accountId);
      if (accounts && typeof accounts.then === "function") {
        accounts.then(function () { applyAccount(accountId); }, function () { applyAccount(accountId); });
      }
    }
    if (opts.text != null) {
      var body = document.getElementById("compose-body");
      if (body) {
        body.textContent = String(opts.text == null ? "" : opts.text);
        if (typeof body.focus === "function") body.focus();
        if (typeof body.dispatchEvent === "function" && typeof window.Event === "function") {
          body.dispatchEvent(new window.Event("input", { bubbles: true }));
        }
      }
    }
    if (opts.announce && source) {
      var status = document.getElementById("compose-status");
      if (status) {
        status.textContent = t("mail-smart-reply-ready", "Reply to {name} ready to review", {
          name: source.senderName || source.to || source.from || "",
        });
      }
    }
    return true;
  }

  function beginFromButton(button, options) {
    var source = sourceFromButton(button);
    if (!source) return false;
    return begin(source, options);
  }

  window.GBMailReply = {
    begin: begin,
    beginFromButton: beginFromButton,
    sourceFromView: sourceFromView,
    sourceFromContainer: sourceFromContainer,
    sourceFromButton: sourceFromButton,
    isCurrent: isCurrent,
    senderAddress: senderAddress,
    displayName: displayName,
    currentAccountId: currentAccountId,
  };
})();

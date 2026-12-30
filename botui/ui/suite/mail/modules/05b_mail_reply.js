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

  function isMessageView(node) {
    if (!node) return false;
    if (node.classList && typeof node.classList.contains === "function") {
      return node.classList.contains("mail-content-view") ||
        node.classList.contains("thread-view");
    }
    var classes = " " + String(node.className || "") + " ";
    return classes.indexOf(" mail-content-view ") !== -1 ||
      classes.indexOf(" thread-view ") !== -1;
  }

  function findView(node) {
    var current = node || null;
    while (current) {
      if (isMessageView(current)) return current;
      current = current.parentNode || null;
    }
    return null;
  }

  function currentView() {
    if (typeof document.querySelector !== "function") return null;
    return document.querySelector("#mail-content .thread-view") ||
      document.querySelector(".thread-view") ||
      document.querySelector("#mail-content .mail-content-view") ||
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

  function sourceFromView(view, emailId, container, pinnedButton) {
    if (!view) return null;
    var button = pinnedButton || replyButton(view);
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
    return sourceFromView(
      view,
      view && view.getAttribute ? (view.getAttribute("data-email-id") || "") : "",
      null,
      button
    );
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

  function composerIsOpen() {
    var modal = document.getElementById("compose-modal");
    if (!modal) return false;
    if (typeof modal.open === "boolean") return modal.open;
    return !!(modal.hasAttribute && modal.hasAttribute("open"));
  }

  /* #3838 — a second suggestion belongs to the composer already open for this
   * message. Reusing it keeps To/Cc, tracking choices and attachments, and
   * avoids a second reset/draft-restore cycle over the chosen text. */
  function boundTo(source) {
    if (!source || !composerIsOpen()) return false;
    var thread = document.getElementById("compose-in-reply-to");
    var subject = document.getElementById("compose-subject");
    return String((thread && thread.value) || "") === String(source.inReplyTo || "") &&
      String((subject && subject.value) || "") === String(source.subject || "");
  }

  /* The single place a suggestion is written. Replacing textContent (never
   * inserting a node) keeps exactly one copy and leaves the editor editable;
   * the input event is what schedules draft persistence. */
  function applyText(text) {
    var value = String(text == null ? "" : text);
    if (!value) return false;
    var body = document.getElementById("compose-body");
    if (!body) return false;
    body.textContent = value;
    if (typeof body.focus === "function") body.focus();
    if (typeof body.dispatchEvent === "function" && typeof window.Event === "function") {
      body.dispatchEvent(new window.Event("input", { bubbles: true }));
    }
    return true;
  }

  function announceReady(source) {
    var status = document.getElementById("compose-status");
    if (!status) return;
    status.textContent = t("mail-smart-reply-ready", "Reply to {name} ready to review", {
      name: source.senderName || source.to || source.from || "",
    });
  }

  function begin(source, options) {
    var opts = options || {};
    // A suggestion chosen from the same open thread is applied in place; a
    // fresh or differently-bound composer still gets the full reset first.
    var inPlace = !!opts.inPlace && boundTo(source);
    if (!inPlace) {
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
    }
    if (opts.text != null) applyText(opts.text);
    if (opts.announce && source) announceReady(source);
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

/*
 * #3864 — the message a reply is prepared for is the message the reader can
 * see open. Expanding a message makes it the target; closing it hands the
 * target to the newest message still open, and leaves no target when every
 * message is closed. The timeline controls, the "Draft a reply" action and the
 * keyboard reply all read the same `is-active-message` class, so the chip,
 * recipient, subject and thread reference can never disagree with the body
 * that is actually expanded.
 */
(function (window, document) {
  if (window.GBMailThreadSelection) return;

  function t(key, fallback, params) {
    if (window.GBMailTriage) return window.GBMailTriage.t(key, fallback, params);
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (!params) return text;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, text);
  }

  function esc(value) {
    var node = document.createElement("div");
    node.textContent = value == null ? "" : String(value);
    return node.innerHTML;
  }

  function messages(view) {
    return Array.prototype.slice.call(view.querySelectorAll(".thread-message"));
  }

  function selected(view) {
    return view.querySelector(".thread-message.is-active-message");
  }

  function newestOpen(view, skip) {
    var open = messages(view).filter(function (message) {
      return message.open === true && message !== skip;
    });
    return open.length ? open[open.length - 1] : null;
  }

  /* Sets the class without consulting `open`: a click handler runs before the
   * browser flips the <details> state, and the intent is what matters there. */
  function remember(view, message) {
    messages(view).forEach(function (other) {
      other.classList.toggle("is-active-message", other === message);
    });
    return message;
  }

  function setTarget(view, message) {
    return remember(view, message && message.open === true ? message : null);
  }

  function target(view) {
    return selected(view);
  }

  /* Keeps a still-open target, otherwise falls back to the newest open one. */
  function reconcile(view) {
    var current = selected(view);
    if (current && current.open === true) return current;
    return setTarget(view, newestOpen(view));
  }

  function withClass(node, name) {
    var current = node || null;
    while (current) {
      if (current.classList && current.classList.contains(name)) return current;
      current = current.parentNode || null;
    }
    return null;
  }

  function onToggle(event) {
    var message = event.target;
    if (!message || !message.classList || !message.classList.contains("thread-message")) return;
    var view = withClass(message, "thread-view");
    if (!view) return;
    if (message.open === true) {
      setTarget(view, message);
      return;
    }
    if (message === selected(view)) setTarget(view, newestOpen(view, message));
  }

  function onHeaderClick(event) {
    var node = event.target;
    if (!node || !node.closest) return;
    if (node.closest("button, a, input, textarea, select, .thread-more")) return;
    var summary = node.closest(".thread-msg-header");
    var message = summary ? withClass(summary, "thread-message") : null;
    var view = message ? withClass(message, "thread-view") : null;
    if (!message || !view) return;
    if (message.open === true) {
      if (message === selected(view)) remember(view, newestOpen(view, message));
      return;
    }
    remember(view, message);
  }

  function timeline(view) {
    var header = view.querySelector(".thread-header");
    if (!header || view.querySelector(".thread-reader-tools")) return;
    var host = document.createElement("div");
    host.className = "thread-reader-tools";
    host.innerHTML =
      '<span class="thread-timeline-label">' + esc(t("mail-conversation-timeline", "Conversation timeline")) + "</span>" +
      '<button type="button" class="btn-link" data-mail-collapse>' + esc(t("mail-collapse-all", "Collapse all")) + "</button>" +
      '<button type="button" class="btn-link" data-mail-expand>' + esc(t("mail-expand-all", "Expand all")) + "</button>" +
      '<button type="button" class="btn-secondary" data-mail-draft-chat>' + esc(t("mail-draft-reply-chat", "Draft a reply to this message")) + "</button>";
    header.parentNode.insertBefore(host, header.nextSibling);
    host.querySelector("[data-mail-collapse]").addEventListener("click", function () {
      var all = messages(view);
      var newest = all.length ? all[all.length - 1] : null;
      all.forEach(function (message) { message.open = message === newest; });
      setTarget(view, newest);
    });
    host.querySelector("[data-mail-expand]").addEventListener("click", function () {
      var before = selected(view);
      messages(view).forEach(function (message) { message.open = true; });
      setTarget(view, before || newestOpen(view));
    });
    host.querySelector("[data-mail-draft-chat]").addEventListener("click", function () {
      if (typeof window.mailDraftReplyWithChat === "function") window.mailDraftReplyWithChat();
    });
  }

  function install(view) {
    if (!view) return;
    timeline(view);
    if (view.getAttribute("data-mail-thread-bound") === "1") return;
    view.setAttribute("data-mail-thread-bound", "1");
    view.addEventListener("toggle", onToggle, true);
    view.addEventListener("click", onHeaderClick);
  }

  window.GBMailThreadSelection = {
    install: install,
    reconcile: reconcile,
    target: target,
    setTarget: setTarget,
  };
})(window, document);

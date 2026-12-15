"use strict";

  /*
   * #3827 — Forward must carry the selected message, not only its subject.
   * openCompose() clears the composer, so the quote is rebuilt right after it:
   * the same HTML then reaches the saved draft and the outgoing request.
   *
   * The capture listener below claims Forward before the legacy reply/forward
   * handler in 05_init_extras.js can reopen the composer and clear the body
   * again. Split out of 01_compose.js to keep both files under 450 lines.
   */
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
  function forwardFindAllClass(root, name, out) {
    if (!root) return out;
    if (forwardHasClass(root, name)) out.push(root);
    var children = root.children || [];
    for (var i = 0; i < children.length; i += 1) {
      forwardFindAllClass(children[i], name, out);
    }
    return out;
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
    // No message wrapper: the pane is still a skeleton or the action is
    // detached. Fail closed instead of quoting whatever body happens to be
    // first in #mail-content (a silent wrong-message forward).
    return null;
  }
  function forwardButtonFor(target) {
    var node = target;
    while (node) {
      if (node.getAttribute && node.getAttribute("data-forward-from") !== null) return node;
      node = node.parentNode;
    }
    return null;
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
  // The single-message pane renders the original file names as nodes; the
  // thread renderer resolves them on the server and carries the list on the
  // message (a per-message IMAP read in the browser would be wrong). Both
  // surfaces name the original files. Never inherited from a previous draft
  // (#3826).
  function forwardAttachmentNames(message) {
    var names = [];
    forwardFindAllClass(message, "mail-attachment-name", []).forEach(function (node) {
      var name = forwardReadableText(node).trim();
      if (name && names.indexOf(name) < 0) names.push(name);
    });
    var joined = message && message.getAttribute
      ? message.getAttribute("data-forward-attachments")
      : null;
    String(joined == null ? "" : joined).split(",").forEach(function (name) {
      var trimmed = name.trim();
      if (trimmed && names.indexOf(trimmed) < 0) names.push(trimmed);
    });
    return names;
  }
  function forwardHasAttachments(message) {
    return !!(message && message.getAttribute
      && message.getAttribute("data-forward-has-attachments") != null);
  }
  // #3827 — a message whose body never arrived is a load failure, not an empty
  // original. Only a body node that exists and reads empty is "no text body".
  function forwardBodyNode(message) {
    return forwardFindClass(message, "mail-body")
      || forwardFindClass(message, "mail-body-plain");
  }
  function forwardSourceFailed(message) {
    if (!message) return true;
    if (message.getAttribute && message.getAttribute("aria-busy") === "true") return true;
    return !forwardBodyNode(message);
  }
  function forwardFindByAttr(root, name) {
    if (!root) return null;
    if (root.getAttribute && root.getAttribute(name) != null) return root;
    var children = root.children || [];
    for (var i = 0; i < children.length; i += 1) {
      var found = forwardFindByAttr(children[i], name);
      if (found) return found;
    }
    return null;
  }
  function forwardLoadFailureHost(message) {
    return message || document.getElementById("mail-content");
  }
  function clearForwardLoadFailure(message) {
    var panel = forwardFindClass(forwardLoadFailureHost(message), "mail-forward-load-error");
    if (panel && panel.remove) panel.remove();
  }
  // #3827 — Retry re-reads the pane (the body may have arrived after a slow
  // swap) and, when the fragment itself failed, re-requests it through HTMX.
  // Cancel leaves the composer closed: the user never sends a silent empty
  // forward.
  function forwardReloadPane(message) {
    if (!window.htmx || typeof window.htmx.ajax !== "function") return false;
    var view = message;
    while (view && !forwardHasClass(view, "thread-view")) view = view.parentNode;
    if (view && view.getAttribute) {
      var threadId = view.getAttribute("data-thread-id");
      var refresh = forwardFindByAttr(view, "hx-get");
      var folder = "inbox";
      if (refresh) {
        var match = /[?&]folder=([^&]+)/.exec(String(refresh.getAttribute("hx-get") || ""));
        if (match) folder = decodeURIComponent(match[1]);
      }
      if (threadId) {
        window.htmx.ajax("GET", "/api/ui/email/thread/" + encodeURIComponent(threadId)
          + "?folder=" + encodeURIComponent(folder),
        { target: "#mail-content", swap: "innerHTML" });
        return true;
      }
    }
    var owner = forwardFindByAttr(message, "data-email-id");
    if (!owner) return false;
    window.htmx.ajax("GET", "/api/ui/email/content/"
      + encodeURIComponent(owner.getAttribute("data-email-id")),
    { target: "#mail-content", swap: "innerHTML" });
    return true;
  }
  function showForwardLoadFailure(button, message) {
    var host = forwardLoadFailureHost(message);
    if (!host) return;
    clearForwardLoadFailure(message);
    var panel = document.createElement("div");
    panel.className = "mail-forward-load-error";
    panel.setAttribute("role", "status");
    panel.setAttribute("aria-live", "polite");
    panel.setAttribute("data-mail-forward-load-error", "1");
    var text = document.createElement("p");
    text.textContent = mailT("mail-forward-load-failed",
      "The original message could not be loaded, so it was not forwarded.");
    panel.appendChild(text);
    var retry = document.createElement("button");
    retry.type = "button";
    retry.className = "btn-link";
    retry.setAttribute("data-mail-forward-retry", "1");
    retry.textContent = mailT("action-retry", "Retry");
    retry.addEventListener("click", function () {
      if (forwardSourceFailed(message)) {
        panel.setAttribute("aria-busy", "true");
        forwardReloadPane(message);
        panel.removeAttribute("aria-busy");
        return;
      }
      clearForwardLoadFailure(message);
      openForwardFrom(button);
    });
    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "btn-link";
    cancel.setAttribute("data-mail-forward-cancel", "1");
    cancel.textContent = mailT("action-cancel", "Cancel");
    cancel.addEventListener("click", function () {
      clearForwardLoadFailure(message);
    });
    panel.appendChild(retry);
    panel.appendChild(cancel);
    host.appendChild(panel);
    if (retry.focus) retry.focus();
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
    if (!message || typeof window.openCompose !== "function") return false;
    // #3827 — a fragment that never delivered its body cannot be quoted. Stop
    // before openCompose() clears the composer and offer Retry/Cancel instead.
    if (forwardSourceFailed(message)) {
      showForwardLoadFailure(button, message);
      return true;
    }
    clearForwardLoadFailure(message);
    var meta = forwardMeta(button, message);
    window.openCompose();
    if (typeof window.loadMailAccounts === "function") window.loadMailAccounts(true);
    // #3024/#3827 — a forward starts with empty recipients and never carries
    // a previous draft's files; openCompose/resetComposeModel guarantee both.
    if (window.GBRecipientChips && typeof window.GBRecipientChips.setValues === "function") {
      window.GBRecipientChips.setValues({ to: "", cc: "", bcc: "" });
    }
    // #3024 — the original subject is carried verbatim: Forward adds no prefix.
    var subject = document.getElementById("compose-subject");
    if (subject) subject.value = meta.subject;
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
    var files = forwardAttachmentNames(message);
    if (files.length) {
      facts.push(mailT("mail-forward-attachments", "Attachments: {value}", {
        value: files.join(", "),
      }));
    } else if (forwardHasAttachments(message)) {
      facts.push(mailT("mail-forward-attachments-unnamed",
        "Attachments: included (file names unavailable)"));
    }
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
  };

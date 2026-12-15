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
  // Only the single-message pane renders the original file names; the thread
  // renderer keeps a has-attachments flag, so a thread forward lists nothing
  // it cannot name. Never inherited from a previous draft (#3826).
  function forwardAttachmentNames(message) {
    var nodes = forwardFindAllClass(message, "mail-attachment-name", []);
    var names = [];
    nodes.forEach(function (node) {
      var name = forwardReadableText(node).trim();
      if (name && names.indexOf(name) < 0) names.push(name);
    });
    return names;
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

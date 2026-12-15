"use strict";

/*
 * Mail reader (#3502): reply in place, the conversation timeline controls and
 * the contextual Chat handoff.
 *
 * "Draft a reply to this message" opens the reply composer with the exact
 * reference shown in a removable chip. Nothing is sent, and nothing is added
 * to the body until the reader presses an explicit button. The shared
 * `GBEntityChat` panel is used when the suite provides it; the access of the
 * referenced conversation is re-checked before anything is inserted.
 */
(function (window, document) {
  if (window.GBMailReader) return;

  var activeChip = null;

  function t(key, fallback, params) {
    if (window.GBMailTriage) return window.GBMailTriage.t(key, fallback, params);
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (!params) return text;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, text);
  }

  function announce(message, kind) {
    if (window.GBMailTriage) window.GBMailTriage.announce(message, kind);
  }

  function esc(value) {
    var node = document.createElement("div");
    node.textContent = value == null ? "" : String(value);
    return node.innerHTML;
  }

  function activeView() {
    return document.querySelector("#mail-content .thread-view");
  }

  function currentFolder() {
    return window.GBMailTriage ? window.GBMailTriage.currentFolder() : "inbox";
  }

  function reference(view) {
    var heading = view.querySelector(".thread-heading h2");
    var subject = heading ? heading.textContent.trim() : "";
    var messages = view.querySelectorAll(".thread-message");
    var selected = view.querySelector(".thread-message.is-active-message");
    var newest = messages.length ? messages[messages.length - 1] : null;
    var source = selected || newest;
    var senderEl = source ? source.querySelector(".thread-from") : null;
    var sender = senderEl ? senderEl.textContent.replace(/[<>]/g, "").trim() : "";
    return {
      id: view.getAttribute("data-thread-id") || "",
      subject: subject,
      sender: sender,
      count: messages.length,
    };
  }

  /* Re-reads the conversation before the reference is used. A revoked or
   * deleted conversation answers 401/404 and nothing is inserted. */
  function verifyAccess(ref) {
    if (!ref.id) return Promise.resolve(false);
    var url = "/api/ui/email/thread/" + encodeURIComponent(ref.id) +
      "?folder=" + encodeURIComponent(currentFolder());
    var fetchImpl = window.mailFetch || window.fetch;
    return fetchImpl(url, { credentials: "same-origin", headers: { Accept: "text/html" } })
      .then(function (response) { return response.ok; })
      .catch(function () { return false; });
  }

  /* The scoped context the shared handoff stages in the Chat composer. It is
   * the same identity the chip shows and never includes the message body. */
  function contextLines(ref) {
    return [
      t("mail-chat-context-prefix", "Context: {type} {label}", {
        type: t("mail-chat-type-mail", "mail"),
        label: ref.subject,
      }),
      "- " + t("mail-chat-reference", "Message: {subject}", { subject: ref.subject }),
      "- " + t("mail-chat-sender", "From: {sender}", { sender: ref.sender || "—" }),
      "- " + t("mail-chat-messages", "Messages in the conversation: {count}", { count: ref.count }),
      "- " + t("mail-chat-folder", "Folder") + ": " + currentFolder(),
    ];
  }

  function composeBody() {
    return document.getElementById("compose-body");
  }

  /* #3837 — only reviewed reply prose may reach the composer. The private
   * question and the thread facts are internal metadata; a provider that
   * echoes either back is filtered before insertion. */
  function internalLine(value) {
    return /^(?:context|question|message|from|folder|messages in the conversation)\s*:/i
      .test(String(value || "").trim());
  }

  function publicProse(value, ref, question) {
    var asked = String(question == null ? "" : question).trim();
    var facts = t("mail-chat-from-line", "From {sender} · {count} messages in this conversation", {
      sender: ref && ref.sender ? ref.sender : "—",
      count: ref && ref.count ? ref.count : 0,
    });
    var kept = [];
    String(value == null ? "" : value).replace(/\r\n?/g, "\n").split("\n").forEach(function (line) {
      var trimmed = line.trim();
      if ((asked && trimmed === asked) || trimmed === facts || internalLine(trimmed)) return;
      kept.push(line.replace(/\s+$/, ""));
    });
    return kept.join("\n").replace(/\n{3,}/g, "\n\n").trim();
  }

  /* An async access check is invalid if the active draft changed meanwhile. */
  function draftIdentity(ref) {
    var form = document.getElementById("compose-form");
    var thread = document.getElementById("compose-in-reply-to");
    var subject = document.getElementById("compose-subject");
    var view = activeView();
    return [
      form ? form.getAttribute("data-draft-id") || "" : "",
      thread ? thread.value || "" : "",
      subject ? subject.value || "" : "",
      view ? view.getAttribute("data-thread-id") || "" : "",
      ref ? ref.id || "" : "",
    ].join("\u0000");
  }

  function insertAtCursor(body, text) {
    if (!body || !text) return false;
    if (typeof body.focus === "function") body.focus();
    if (typeof document.execCommand === "function") {
      try {
        if (document.execCommand("insertText", false, text)) return true;
      } catch (error) {
        /* Fall back to the plain append below. */
      }
    }
    body.innerHTML = String(body.innerHTML || "") + esc(text).replace(/\n/g, "<br>");
    return true;
  }

  function undoInsert() {
    var body = composeBody();
    if (!body || typeof body.__mailChatUndo !== "string") return false;
    body.innerHTML = body.__mailChatUndo;
    delete body.__mailChatUndo;
    if (typeof body.focus === "function") body.focus();
    return true;
  }
  function openReply(ref) {
    if (typeof window.openCompose !== "function") return false;
    var view = activeView();
    var selected = view ? view.querySelector(".thread-message.is-active-message") : null;
    var reply = selected
      ? selected.querySelector(".thread-msg-action[data-reply-from]")
      : (view ? view.querySelector(".thread-reply-primary") : null);
    window.openCompose();
    var to = document.getElementById("compose-to");
    var subject = document.getElementById("compose-subject");
    if (to && reply) to.value = reply.getAttribute("data-reply-from") || "";
    if (subject && reply) subject.value = reply.getAttribute("data-reply-subject") || "";
    var thread = document.getElementById("compose-in-reply-to");
    if (thread && reply) thread.value = reply.getAttribute("data-in-reply-to") || "";
    return true;
  }

  function removeChip() {
    activeChip = null;
    var chip = document.getElementById("mail-chat-context");
    if (chip && chip.parentNode) chip.parentNode.removeChild(chip);
  }

  function buildChip(ref) {
    removeChip();
    var host = document.createElement("section");
    host.id = "mail-chat-context";
    host.className = "mail-chat-context";
    host.setAttribute("role", "group");
    host.setAttribute("aria-label", t("mail-chat-includes", "What will be added"));
    host.innerHTML =
      '<div class="mail-chat-context-head">' +
      '<span class="gb-entity-chip-label">' + esc(t("mail-chat-reference", "Message: {subject}", { subject: ref.subject })) + "</span>" +
      '<button type="button" class="gb-entity-chip-remove" data-mail-chat-remove aria-label="' +
      esc(t("mail-chat-remove-context", "Remove context")) + '">&times;</button></div>' +
      '<p class="mail-chat-context-facts">' + esc(t("mail-chat-from-line", "From {sender} · {count} messages in this conversation", {
        sender: ref.sender || "—",
        count: ref.count,
      })) + "</p>" +
      '<label class="mail-chat-question-label"><span data-i18n="mail-chat-question">Your question</span>' +
      '<textarea class="mail-chat-question" rows="2">' +
      esc(t("mail-chat-default-question", "Draft a polite reply to this message.")) + "</textarea></label>" +
      '<p class="mail-chat-context-status" role="status" aria-live="polite"></p>' +
      '<div class="mail-chat-review" hidden></div>' +
      '<div class="mail-chat-context-actions">' +
      '<button type="button" class="btn-secondary" data-mail-chat-ask>' + esc(t("mail-chat-ask", "Ask Chat")) + "</button>" +
      '<button type="button" class="btn-primary" data-mail-chat-insert disabled>' + esc(t("mail-chat-insert", "Add to the reply draft")) + "</button>" +
      "</div>";
    var modalBody = document.querySelector("#compose-form #compose-body");
    if (modalBody && modalBody.parentNode) modalBody.parentNode.insertBefore(host, modalBody);
    else document.body.appendChild(host);

    var status = host.querySelector(".mail-chat-context-status");
    var question = host.querySelector(".mail-chat-question");
    var insert = host.querySelector("[data-mail-chat-insert]");
    var preview = host.querySelector(".mail-chat-review");
    var reviewed = "";

    /* The preview and the insert button only become live after a reply was
     * produced. The private question and the source facts never enter it. */
    function offer(value) {
      var prose = publicProse(value, ref, question ? question.value : "");
      reviewed = prose;
      if (insert) insert.disabled = !prose;
      if (preview) {
        preview.textContent = prose;
        preview.hidden = !prose;
      }
      if (status) {
        status.textContent = prose
          ? t("mail-chat-review-ready", "A reply is ready. Review it before adding it to the draft.")
          : "";
      }
    }

    function insertNow() {
      if (!reviewed) {
        if (status) status.textContent = t("mail-chat-review-empty", "Prepare a reply in Chat first, then review it here.");
        return Promise.resolve(false);
      }
      var body = composeBody();
      if (!body) {
        if (status) status.textContent = t("mail-chat-unavailable", "The chat is not available right now. Open Chat and try again.");
        return Promise.resolve(false);
      }
      var identity = draftIdentity(ref);
      var snippet = reviewed;
      if (status) status.textContent = t("mail-chat-checking", "Checking access…");
      return verifyAccess(ref).then(function (allowed) {
        if (!allowed) {
          if (status) status.textContent = t("mail-chat-access-denied", "You no longer have access to this item.");
          return false;
        }
        if (body !== composeBody() || draftIdentity(ref) !== identity || reviewed !== snippet) {
          if (status) status.textContent = t("mail-chat-review-stale", "The draft changed while the reply was prepared. Review the suggestion again.");
          return false;
        }
        body.__mailChatUndo = String(body.innerHTML || "");
        if (!insertAtCursor(body, snippet)) {
          if (status) status.textContent = t("mail-chat-unavailable", "The chat is not available right now. Open Chat and try again.");
          return false;
        }
        reviewed = "";
        if (insert) insert.disabled = true;
        if (preview) {
          preview.textContent = "";
          preview.hidden = true;
        }
        if (typeof body.dispatchEvent === "function" && typeof window.Event === "function") {
          body.dispatchEvent(new window.Event("input", { bubbles: true }));
        }
        if (status) status.textContent = t("mail-chat-inserted", "Added to the reply draft. Review and send it when ready.");
        return true;
      });
    }

    activeChip = {
      ref: ref,
      host: host,
      insert: insert,
      offer: offer,
      insertNow: insertNow,
      canInsert: function () { return !!reviewed && !!insert && !insert.disabled; },
    };

    host.querySelector("[data-mail-chat-remove]").addEventListener("click", function () {
      if (status) status.textContent = "";
      removeChip();
    });
    if (insert) insert.addEventListener("click", function () { insertNow(); });
    host.querySelector("[data-mail-chat-ask]").addEventListener("click", function () {
      var questionText = String(question.value || "").trim();
      if (!questionText) {
        status.textContent = t("mail-chat-question-required", "Write a question first.");
        question.focus();
        return;
      }
      status.textContent = t("mail-chat-checking", "Checking access…");
      verifyAccess(ref).then(function (allowed) {
        var live = activeView();
        // Never hand off a thread that changed during the access check.
        if (!allowed || !live || live.getAttribute("data-thread-id") !== ref.id) {
          status.textContent = t("mail-chat-access-denied", "You no longer have access to this conversation.");
          return;
        }
        var shared = window.GBEntityChat;
        if (!shared || typeof shared.handoff !== "function") {
          status.textContent = t("mail-chat-unavailable", "The chat is not available right now. Open Chat and try again.");
          question.focus();
          return;
        }
        status.textContent = t("mail-chat-opening", "Opening the conversation…");
        var result;
        try {
          // The shared handoff validates the access again and stages a scoped
          // draft in Chat. Nothing is sent and the question stays editable.
          result = shared.handoff("mail:" + ref.id, contextLines(ref).join("\n"), questionText, {
            checkAccess: function () {
              var current = activeView();
              return !!current && current.getAttribute("data-thread-id") === ref.id;
            },
          });
        } catch (error) {
          result = null;
        }
        if (!result || result.ok !== true) {
          // Surface the real failure instead of the review instruction.
          status.textContent = (result && result.reason) ||
            t("mail-chat-unavailable", "The chat is not available right now. Open Chat and try again.");
          question.focus();
          return;
        }
        status.textContent = t("mail-chat-review", "Review the context, then add it to the chat draft.");
      }, function () {
        status.textContent = t("mail-chat-access-denied", "You no longer have access to this conversation.");
      });
    });
    return host;
  }

  /* A Chat reply that finishes while the chip is open becomes the reviewed
   * snippet. It is displayed in the chip first; only the explicit insert
   * button may add it to the draft. */
  function reviewReply(text, refId) {
    if (!activeChip) return false;
    if (refId && String(refId) !== String(activeChip.ref.id)) return false;
    activeChip.offer(text);
    return true;
  }

  function captureChatReply(event) {
    if (!activeChip || !activeChip.host || !activeChip.host.parentNode) return;
    var content = event && event.detail ? event.detail.content : "";
    activeChip.offer(content);
  }

  function draftReplyWithChat() {
    var view = activeView();
    if (!view) {
      announce(t("mail-thread-empty", "No messages in this conversation"), "warning");
      return;
    }
    var ref = reference(view);
    if (!openReply(ref)) return;
    buildChip(ref);
    if (window.GBMailTriage) window.GBMailTriage.focusRow(null);
  }

  /* Timeline controls: compact by default, newest message open. The reader
   * can collapse everything or expand every message without losing the
   * scroll position or the unsent reply. */
  function timelineControls(view) {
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
      Array.prototype.slice.call(view.querySelectorAll(".thread-message")).forEach(function (message, index) {
        message.open = index === view.querySelectorAll(".thread-message").length - 1;
      });
    });
    host.querySelector("[data-mail-expand]").addEventListener("click", function () {
      Array.prototype.slice.call(view.querySelectorAll(".thread-message")).forEach(function (message) {
        message.open = true;
      });
    });
    host.querySelector("[data-mail-draft-chat]").addEventListener("click", draftReplyWithChat);
  }

  function markActiveMessage(event) {
    var summary = event.target.closest ? event.target.closest(".thread-msg-header") : null;
    if (!summary) return;
    var message = summary.parentNode;
    Array.prototype.slice.call(document.querySelectorAll(".thread-message")).forEach(function (other) {
      other.classList.toggle("is-active-message", other === message);
    });
  }

  function enhanceReader() {
    var view = activeView();
    if (!view) return;
    timelineControls(view);
    var messages = view.querySelectorAll(".thread-message");
    var newest = messages.length ? messages[messages.length - 1] : null;
    if (newest && !view.querySelector(".is-active-message")) newest.classList.add("is-active-message");
  }

  function clearChipOnCompose() {
    var modal = document.getElementById("compose-modal");
    if (modal && !modal.dataset.mailChatBound) {
      modal.dataset.mailChatBound = "1";
      modal.addEventListener("close", removeChip);
    }
    document.addEventListener("click", function (event) {
      var target = event.target;
      if (!target || !target.closest) return;
      if (target.closest("#compose-btn, [onclick*='openCompose'], [onclick*='closeCompose']")) {
        removeChip();
      }
    }, true);
  }

  document.addEventListener("click", markActiveMessage, true);
  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event.detail && event.detail.target;
    if (target && target.id === "mail-content") enhanceReader();
  });
  document.addEventListener("DOMContentLoaded", function () {
    enhanceReader();
    clearChipOnCompose();
  });
  if (typeof window.addEventListener === "function") {
    window.addEventListener("gb-chat-bot-complete", captureChatReply);
  }

  window.mailDraftReplyWithChat = draftReplyWithChat;
  window.GBMailReader = {
    reference: reference,
    verifyAccess: verifyAccess,
    draftReplyWithChat: draftReplyWithChat,
    review: reviewReply,
    insertReviewed: function () {
      return activeChip ? activeChip.insertNow() : Promise.resolve(false);
    },
    canInsert: function () {
      return !!(activeChip && activeChip.canInsert && activeChip.canInsert());
    },
    undoInsert: undoInsert,
    enhanceReader: enhanceReader,
  };
})(window, document);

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

  function contextBlock(ref, question) {
    return [
      t("mail-chat-context-prefix", "Context: {type} {label}", {
        type: t("mail-chat-type-mail", "mail"),
        label: ref.subject,
      }),
      "- " + t("mail-chat-reference", "Message: {subject}", { subject: ref.subject }),
      "- " + t("mail-chat-sender", "From: {sender}", { sender: ref.sender || "—" }),
      "- " + t("mail-chat-messages", "Messages in the conversation: {count}", { count: ref.count }),
      "",
      t("mail-chat-question-prefix", "Question: {question}", { question: question }),
    ].join("\n");
  }

  function composeBody() {
    return document.getElementById("compose-body");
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
      '<div class="mail-chat-context-actions">' +
      '<button type="button" class="btn-secondary" data-mail-chat-ask>' + esc(t("mail-chat-ask", "Ask Chat")) + "</button>" +
      '<button type="button" class="btn-primary" data-mail-chat-insert>' + esc(t("mail-chat-insert", "Add to the reply draft")) + "</button>" +
      "</div>";
    var modalBody = document.querySelector("#compose-form #compose-body");
    if (modalBody && modalBody.parentNode) modalBody.parentNode.insertBefore(host, modalBody);
    else document.body.appendChild(host);

    var status = host.querySelector(".mail-chat-context-status");
    var question = host.querySelector(".mail-chat-question");
    host.querySelector("[data-mail-chat-remove]").addEventListener("click", function () {
      if (status) status.textContent = "";
      removeChip();
    });
    host.querySelector("[data-mail-chat-insert]").addEventListener("click", function () {
      status.textContent = t("mail-chat-checking", "Checking access…");
      verifyAccess(ref).then(function (allowed) {
        if (!allowed) {
          status.textContent = t("mail-chat-access-denied", "You no longer have access to this item.");
          return;
        }
        var body = composeBody();
        if (!body) {
          status.textContent = t("mail-chat-unavailable", "The chat is not available right now. Open Chat and try again.");
          return;
        }
        var block = contextBlock(ref, String(question.value || "").trim());
        var existing = String(body.innerHTML || "");
        body.innerHTML = existing ? existing + "<br><br>" + esc(block).replace(/\n/g, "<br>") : esc(block).replace(/\n/g, "<br>");
        body.focus();
        status.textContent = t("mail-chat-inserted", "Added to the reply draft. Review and send it when ready.");
      });
    });
    host.querySelector("[data-mail-chat-ask]").addEventListener("click", function () {
      status.textContent = t("mail-chat-checking", "Checking access…");
      verifyAccess(ref).then(function (allowed) {
        if (!allowed) {
          status.textContent = t("mail-chat-access-denied", "You no longer have access to this item.");
          return;
        }
        var shared = window.GBEntityChat;
        if (!shared || typeof shared.open !== "function") {
          status.textContent = t("mail-chat-unavailable", "The chat is not available right now. Open Chat and try again.");
          return;
        }
        shared.open({
          app: "mail",
          entity: { type: "mail", id: ref.id, label: ref.subject },
          facts: [
            { label: t("mail-chat-sender", "From"), value: ref.sender || "—" },
            { label: t("mail-chat-messages", "Messages"), value: String(ref.count) },
            { label: t("mail-chat-folder", "Folder"), value: currentFolder() },
          ],
          question: String(question.value || "").trim(),
          verify: function () { return verifyAccess(ref); },
        });
        status.textContent = t("mail-chat-review", "Review the context, then add it to the chat draft.");
      });
    });
    return host;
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

  window.mailDraftReplyWithChat = draftReplyWithChat;
  window.GBMailReader = {
    reference: reference,
    verifyAccess: verifyAccess,
    draftReplyWithChat: draftReplyWithChat,
    enhanceReader: enhanceReader,
  };
})(window, document);

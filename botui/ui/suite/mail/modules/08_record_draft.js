"use strict";

/*
 * #3487 — consume the draft queued by the suite's shared Send email action.
 *
 * The shared module (js/gb-send-email.js) stores `{ token, draft }` entries in
 * sessionStorage and opens Mail with `compose=1&draft=<token>`. This module
 * moves that draft into the composer — recipient, subject and a context line —
 * and never submits the form. The user reviews and sends it in Mail.
 *
 * An already-open composer is preserved: its text is saved as a Mail draft
 * first. If that save does not produce a draft id (no account, offline, or a
 * refused request), the new draft stays queued and the composer is untouched.
 */
(function (window, document) {
  if (window.GBMailRecordDraft) return;

  var STORE_KEY = "gb-mail-record-drafts";
  var pendingToken = null;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    if (!params) return fallback;
    return String(fallback).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name)
        ? String(params[name])
        : token;
    });
  }

  function escapeHtml(value) {
    if (window.GBShared && window.GBShared.html && window.GBShared.html.escape) {
      return window.GBShared.html.escape(value);
    }
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function readQueue() {
    try {
      var raw = window.sessionStorage.getItem(STORE_KEY);
      if (!raw) return inMemoryQueue();
      var parsed = JSON.parse(raw);
      return Array.isArray(parsed) ? parsed : inMemoryQueue();
    } catch (error) {
      return inMemoryQueue();
    }
  }

  function inMemoryQueue() {
    var draft = window.__gbMailPendingDraft;
    return draft ? [{ token: "memory", draft: draft }] : [];
  }

  function writeQueue(queue) {
    try {
      if (!queue.length) {
        window.sessionStorage.removeItem(STORE_KEY);
        return;
      }
      window.sessionStorage.setItem(STORE_KEY, JSON.stringify(queue));
    } catch (error) {
      /* the composer is still usable when storage is unavailable */
    }
  }

  function currentParams() {
    var appParams = window.__gbAppParams__ || {};
    var search = null;
    try {
      search = new window.URLSearchParams(window.location.search || "");
    } catch (error) {
      search = null;
    }
    return {
      compose: appParams.compose || (search && search.get("compose")) || "",
      draft: appParams.draft || (search && search.get("draft")) || ""
    };
  }

  function field(id) {
    return document.getElementById(id) || null;
  }

  function bodyNode() {
    return field("compose-body");
  }

  function hasComposerContent() {
    var form = field("compose-form");
    if (!form) return false;
    var modal = field("compose-modal");
    // A closed composer may still carry the last saved draft id; it is not a
    // reason to treat the next fresh compose as occupied.
    if (modal && modal.open && form.getAttribute("data-draft-id")) return true;
    var chips = window.GBRecipientChips;
    if (chips && typeof chips.valueFor === "function" &&
        (chips.valueFor("to") || chips.valueFor("cc") || chips.valueFor("bcc"))) {
      return true;
    }
    if ((field("compose-to") || {}).value) return true;
    if ((field("compose-subject") || {}).value) return true;
    var body = bodyNode();
    if (body && String(body.textContent || "").trim()) return true;
    var cc = form.querySelector('input[name="cc"]');
    var bcc = form.querySelector('input[name="bcc"]');
    if (cc && String(cc.value || "").trim()) return true;
    if (bcc && String(bcc.value || "").trim()) return true;
    return Array.isArray(window.__mailPendingAttachments) &&
      window.__mailPendingAttachments.length > 0;
  }

  function setValue(id, value) {
    var input = field(id);
    if (input) input.value = value == null ? "" : String(value);
  }

  function clearComposer() {
    var form = field("compose-form");
    if (form) form.removeAttribute("data-draft-id");
    if (window.GBRecipientChips && typeof window.GBRecipientChips.reset === "function") {
      window.GBRecipientChips.reset();
    }
    ["compose-to", "compose-subject", "compose-in-reply-to"].forEach(function (id) {
      setValue(id, "");
    });
    if (form) {
      var cc = form.querySelector('input[name="cc"]');
      var bcc = form.querySelector('input[name="bcc"]');
      if (cc) cc.value = "";
      if (bcc) bcc.value = "";
    }
    var hidden = field("compose-body-hidden");
    if (hidden) hidden.value = "";
    var body = bodyNode();
    if (body) body.innerHTML = "";
    var attachments = field("compose-attachments");
    if (attachments) attachments.replaceChildren();
    window.__mailPendingAttachments = [];
  }

  function applyDraft(draft) {
    if (!draft) return false;
    var modal = field("compose-modal");
    var wasOpen = !!(modal && modal.open);
    if (!wasOpen) {
      if (typeof window.openCompose !== "function") return false;
      window.openCompose();
    }
    clearComposer();
    if (window.GBRecipientChips && typeof window.GBRecipientChips.setValues === "function") {
      window.GBRecipientChips.setValues({ to: draft.to, cc: "", bcc: "" });
    } else {
      setValue("compose-to", draft.to);
    }
    setValue("compose-subject", draft.subject);
    var body = bodyNode();
    if (body) {
      var text = String(draft.body == null ? "" : draft.body);
      body.innerHTML = escapeHtml(text).replace(/\r?\n/g, "<br>");
      body.focus();
      try {
        var selection = window.getSelection();
        var range = document.createRange();
        range.selectNodeContents(body);
        range.collapse(true);
        if (selection) {
          selection.removeAllRanges();
          selection.addRange(range);
        }
      } catch (error) {
        /* older engines: focus is enough */
      }
    }
    if (typeof window.mailStatus === "function") {
      window.mailStatus(
        t("mail-record-draft-ready", "Draft ready in Mail — review it and send when you are ready. Nothing was sent."),
        "success"
      );
    }
    return true;
  }

  function waiting() {
    if (typeof window.mailStatus === "function") {
      window.mailStatus(
        t("mail-record-draft-waiting", "Another draft is open. Finish or discard it, then choose Send email again."),
        "error"
      );
    }
    return false;
  }

  function saveThenReplace(draft) {
    if (Array.isArray(window.__mailPendingAttachments) &&
        window.__mailPendingAttachments.length > 0) {
      // Attachments belong to the open draft and cannot be written to the
      // server draft row, so replacing the composer would drop them.
      return Promise.resolve(waiting());
    }
    if (typeof window.saveDraft !== "function") return Promise.resolve(waiting());
    var form = field("compose-form");
    if (!form) return Promise.resolve(waiting());
    // A saved draft id would make saveDraft update the old row in place. Drop
    // it so the current text is written as a new copy: the existing draft is
    // preserved even when this save fails.
    form.removeAttribute("data-draft-id");
    var result;
    try {
      result = window.saveDraft();
    } catch (error) {
      return Promise.resolve(waiting());
    }
    return Promise.resolve(result).then(function () {
      // saveDraft keeps the text in the composer on every failure path, so a
      // missing draft id means "not preserved on the server yet".
      if (!form.getAttribute("data-draft-id")) return waiting();
      return applyDraft(draft);
    }).catch(function () { return waiting(); });
  }

  function consume() {
    var queue = readQueue();
    if (!queue.length) return false;
    var token = pendingToken || (currentParams().draft || "");
    var index = 0;
    if (token) {
      var found = queue.findIndex(function (entry) {
        return entry && entry.token === token;
      });
      if (found >= 0) index = found;
    }
    var entry = queue[index];
    var draft = entry && entry.draft;
    if (!draft) {
      queue.splice(index, 1);
      writeQueue(queue);
      return false;
    }
    var proceed = hasComposerContent()
      ? saveThenReplace(draft)
      : Promise.resolve(applyDraft(draft));
    return proceed.then(function (applied) {
      if (!applied) return false;
      if (window.__gbMailPendingDraft === entry.draft) {
        window.__gbMailPendingDraft = null;
      }
      var remaining = readQueue().filter(function (item) {
        return !(item && item.token === entry.token);
      });
      writeQueue(remaining);
      return true;
    });
  }

  function maybeConsume() {
    var params = currentParams();
    if (!params.compose && !params.draft) return;
    pendingToken = params.draft || null;
    consume();
  }

  document.addEventListener("gb:deep-link", function (event) {
    var detail = event && event.detail ? event.detail : {};
    if (detail.appId !== "mail") return;
    pendingToken = (detail.params && detail.params.draft) || null;
    consume();
  });

  window.GBMailRecordDraft = {
    consume: consume,
    hasComposerContent: hasComposerContent
  };

  // The fragment is injected before the deep-link event can reach the new
  // listeners; this catches the first open. A later deep link uses the event.
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", maybeConsume);
  } else {
    maybeConsume();
  }
})(window, document);

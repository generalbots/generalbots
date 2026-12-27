"use strict";

/* #3890 — a template opens an editable draft.
 *
 * The list fragment renders one button per template with its id, subject and
 * body in data attributes. This module owns the single delegated click
 * handler for the Mail instance: it fills Subject and the sanitized body and
 * leaves the composer editable, so the reader can change the text and send it
 * normally. Recipients are never copied; nothing is sent here. */
(function () {
  function field(id) {
    return document.getElementById(id);
  }

  function hasWork() {
    var ids = ["compose-to", "compose-cc", "compose-bcc", "compose-subject"];
    for (var i = 0; i < ids.length; i += 1) {
      var input = field(ids[i]);
      if (input && String(input.value || "").trim()) return true;
    }
    var body = field("compose-body");
    if (body && (String(body.textContent || "").trim() ||
        (body.querySelector && body.querySelector("img, video, audio, object, embed, iframe, canvas, svg, table, hr")))) return true;
    var attachments = window.GBMailDraftAttachments;
    if (attachments && typeof attachments.files === "function") {
      var files = attachments.files();
      if (Array.isArray(files) && files.length) return true;
    }
    return Array.isArray(window.__mailPendingAttachments) && window.__mailPendingAttachments.length > 0;
  }

  function composerOpen() {
    var modal = field("compose-modal");
    if (!modal) return false;
    if (typeof modal.open === "boolean") return modal.open;
    return !!(modal.hasAttribute && modal.hasAttribute("open"));
  }

  function cleanBody(html) {
    var value = String(html == null ? "" : html);
    var sanitizer = window.GBMailSanitize;
    if (sanitizer && typeof sanitizer.html === "function") return sanitizer.html(value);
    var holder = document.createElement("div");
    holder.textContent = value;
    return holder.innerHTML;
  }

  function contentFor(button) {
    if (!button) return null;
    var id = String(button.getAttribute("data-template-id") || "");
    if (!id) return null;
    return {
      id: id,
      name: String(button.getAttribute("data-template-name") || ""),
      subject: String(button.getAttribute("data-template-subject") || ""),
      body: String(button.getAttribute("data-template-body") || ""),
    };
  }

  function fill(template) {
    if (!template) return false;
    if (composerOpen() && typeof window.resetComposeModel === "function") {
      // Reopening a native <dialog> that is already open throws; reuse it.
      window.resetComposeModel();
    } else if (composerOpen()) {
      // Without the composer's reset helper, still drop every recipient so a
      // template can never inherit the previous draft's addresses.
      ["compose-to", "compose-cc", "compose-bcc", "compose-in-reply-to"].forEach(function (id) {
        var input = field(id);
        if (input) input.value = "";
      });
      if (window.GBRecipientChips && typeof window.GBRecipientChips.reset === "function") {
        window.GBRecipientChips.reset();
      }
    } else if (typeof window.openCompose === "function") {
      window.openCompose();
    } else {
      var modal = field("compose-modal");
      if (modal && modal.showModal) modal.showModal();
    }
    var subject = field("compose-subject");
    if (subject) subject.value = template.subject;
    var body = field("compose-body");
    if (!body) return false;
    body.innerHTML = cleanBody(template.body);
    var hidden = field("compose-body-hidden");
    if (hidden) hidden.value = body.innerHTML;
    if (typeof body.focus === "function") body.focus();
    if (typeof body.dispatchEvent === "function" && typeof window.Event === "function") {
      body.dispatchEvent(new window.Event("input", { bubbles: true }));
    }
    return true;
  }

  /* A template must not silently replace text the reader is writing. The
   * current composer is minimized first (a durable draft when drafts are
   * available), then the template opens as a separate draft. */
  function openTemplate(template) {
    var drafts = window.GBMailDrafts;
    if (!composerOpen() || !hasWork() || !drafts || typeof drafts.minimize !== "function") {
      return Promise.resolve(fill(template));
    }
    return Promise.resolve(drafts.minimize()).then(function (result) {
      if (result && result.durable === false) return false;
      return fill(template);
    }, function () {
      return false;
    });
  }

  function useButton(button, event) {
    var template = contentFor(button);
    if (!template) return false;
    if (event && typeof event.preventDefault === "function") event.preventDefault();
    openTemplate(template);
    return true;
  }

  function useTemplate(templateId) {
    var id = String(templateId || "");
    if (!id) return false;
    var buttons = document.querySelectorAll("#templates-list button[data-template-id]");
    for (var i = 0; i < buttons.length; i += 1) {
      if (String(buttons[i].getAttribute("data-template-id")) === id) {
        return useButton(buttons[i], null);
      }
    }
    return false;
  }

  // One document-level handler, scoped by the closest template list. It
  // survives an htmx swap of the list contents and a re-injected Mail app
  // without installing a second listener per render.
  if (!window.__gbMailTemplateClickBound) {
    window.__gbMailTemplateClickBound = true;
    document.addEventListener("click", function (event) {
      var target = event && event.target;
      var button = target && target.closest
        ? target.closest("#templates-list button[data-template-id]")
        : null;
      if (button) useButton(button, event);
    });
  }

  window.useTemplate = useTemplate;
  window.GBMailTemplates = { use: useTemplate, fill: fill };
})();

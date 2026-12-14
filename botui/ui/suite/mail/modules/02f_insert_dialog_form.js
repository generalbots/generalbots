"use strict";

/*
 * #3830 — markup and design tokens for the Mail insert link/image form.
 *
 * Split from 02e_insert_dialog.js (state + validation) so neither file grows
 * past the module size limit. The layer is appended inside #compose-modal, so
 * it shares the composer's native top layer and paints above the message.
 */
(function (window, document) {
  if (window.GBMailInsertDialogForm) return;

  var STYLE_ID = "mail-insert-dialog-style";

  function tr(key, fallback) {
    return typeof window.gbT === "function"
      ? window.gbT(key, fallback)
      : fallback;
  }

  function ensureStyle() {
    if (!document || !document.head || document.getElementById(STYLE_ID)) return;
    var style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent = [
      ".mail-insert-layer{position:fixed;inset:0;z-index:var(--z-overlay);display:flex;align-items:center;justify-content:center;padding:var(--id-space-4);background:color-mix(in srgb,var(--id-ink) 38%,transparent);overscroll-behavior:contain;}",
      ".mail-insert-card{box-sizing:border-box;inline-size:min(440px,100%);max-block-size:calc(100vh - 32px);max-block-size:calc(100dvh - 32px);overflow:auto;display:flex;flex-direction:column;gap:var(--id-space-3);padding:var(--id-space-5);background:var(--id-surface-solid);color:var(--id-ink);border:1px solid var(--id-line);border-radius:var(--id-radius-card);box-shadow:var(--id-shadow-float);font-family:var(--id-font-sans);font-size:var(--id-text-sm);}",
      ".mail-insert-title{margin:0;font-size:var(--id-text-md);font-weight:600;line-height:1.3;}",
      ".mail-insert-field{display:flex;flex-direction:column;gap:var(--id-space-1);min-inline-size:0;}",
      ".mail-insert-field label{font-weight:600;}",
      ".mail-insert-field :is(input){box-sizing:border-box;inline-size:100%;min-block-size:44px;padding:0 var(--id-space-2);background:var(--id-surface-solid);color:var(--id-ink);border:1px solid var(--id-line);border-radius:var(--id-radius-control);font:inherit;}",
      ".mail-insert-field :is(input):focus-visible{outline:none;border-color:var(--id-accent);box-shadow:var(--id-focus);}",
      ".mail-insert-field :is(input)[aria-invalid=\"true\"]{border-color:var(--id-danger);}",
      ".mail-insert-error{margin:0;min-block-size:20px;color:var(--id-danger-text);line-height:1.4;}",
      ".mail-insert-actions{display:flex;justify-content:flex-end;gap:var(--id-space-2);flex-wrap:wrap;}",
      ".mail-insert-actions button{box-sizing:border-box;min-block-size:44px;min-inline-size:44px;padding:0 var(--id-space-4);border:1px solid var(--id-line);border-radius:var(--id-radius-control);background:var(--id-surface-solid);color:var(--id-ink);font:inherit;font-weight:600;cursor:pointer;}",
      ".mail-insert-actions button:hover{background:var(--id-hover-bg);}",
      ".mail-insert-actions button:focus-visible{outline:none;box-shadow:var(--id-focus);}",
      ".mail-insert-actions .mail-insert-confirm{background:var(--id-accent);border-color:var(--id-accent);color:var(--id-on-accent);}",
      ".mail-insert-actions .mail-insert-confirm:hover{background:var(--id-accent-hover);}",
      "@media (max-width:520px){.mail-insert-actions{flex-direction:column-reverse;}.mail-insert-actions button{inline-size:100%;}}",
    ].join("");
    (document.head || document.body).appendChild(style);
  }

  function field(labelText, input) {
    var wrap = document.createElement("div");
    wrap.className = "mail-insert-field";
    var label = document.createElement("label");
    label.setAttribute("for", input.id);
    label.textContent = labelText;
    wrap.appendChild(label);
    wrap.appendChild(input);
    return wrap;
  }

  function makeInput(id, type) {
    var input = document.createElement("input");
    input.id = id;
    input.type = type || "text";
    input.setAttribute("autocomplete", type === "url" ? "url" : "off");
    input.setAttribute("spellcheck", "false");
    return input;
  }

  function create(kind, selectedText) {
    ensureStyle();

    var layer = document.createElement("div");
    layer.id = "mail-insert-dialog";
    layer.className = "mail-insert-layer";
    layer.setAttribute("data-mail-insert-dialog", kind);

    var form = document.createElement("form");
    form.className = "mail-insert-card";
    form.setAttribute("role", "dialog");
    form.setAttribute("aria-modal", "true");
    form.setAttribute("aria-labelledby", "mail-insert-title");
    form.setAttribute("novalidate", "");

    var title = document.createElement("h2");
    title.className = "mail-insert-title";
    title.id = "mail-insert-title";
    title.textContent = kind === "image"
      ? tr("mail-command-insert-image", "Insert image")
      : tr("mail-command-insert-link", "Insert link");
    form.appendChild(title);

    var urlInput = makeInput("mail-insert-url", "url");
    urlInput.name = "url";
    urlInput.required = true;
    urlInput.setAttribute("required", "");
    urlInput.setAttribute("inputmode", "url");
    urlInput.setAttribute("placeholder", "https://");
    urlInput.setAttribute("aria-describedby", "mail-insert-error");
    form.appendChild(field(
      kind === "image"
        ? tr("slides-insert-url-label", "Image URL")
        : tr("mail-signature-link-url", "Link address"),
      urlInput
    ));

    var textInput = makeInput("mail-insert-text", "text");
    textInput.name = "text";
    if (selectedText) textInput.value = selectedText;
    form.appendChild(field(
      kind === "image"
        ? tr("slides-charts-alt-text", "Alt text")
        : tr("mail-signature-link-label", "Link label"),
      textInput
    ));

    var error = document.createElement("p");
    error.className = "mail-insert-error";
    error.id = "mail-insert-error";
    error.setAttribute("role", "status");
    error.setAttribute("aria-live", "polite");
    error.hidden = true;
    error.textContent = "";
    form.appendChild(error);

    var actions = document.createElement("div");
    actions.className = "mail-insert-actions";
    var cancelBtn = document.createElement("button");
    cancelBtn.type = "button";
    cancelBtn.className = "mail-insert-cancel";
    cancelBtn.textContent = tr("action-cancel", "Cancel");
    var confirmBtn = document.createElement("button");
    confirmBtn.type = "submit";
    confirmBtn.className = "mail-insert-confirm";
    confirmBtn.textContent = kind === "image"
      ? tr("mail-command-insert-image", "Insert image")
      : tr("mail-command-insert-link", "Insert link");
    actions.appendChild(cancelBtn);
    actions.appendChild(confirmBtn);
    form.appendChild(actions);
    layer.appendChild(form);

    return {
      layer: layer,
      form: form,
      title: title,
      urlInput: urlInput,
      textInput: textInput,
      error: error,
      cancelBtn: cancelBtn,
      confirmBtn: confirmBtn,
    };
  }

  window.GBMailInsertDialogForm = { ensureStyle: ensureStyle, create: create };
})(window, document);

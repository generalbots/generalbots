"use strict";

// #3867 — only these commands are markup toggles. docsFormat records the mark
// and the pre-command range so the editor can send one mark event even when the
// browser omits beforeinput's format inputType.
function docsInlineMarkCommand(command) {
  return command === "bold" || command === "italic" || command === "underline" ? command : "";
}

function docsFormat(command, value) {
  var article = getActiveArticle();
  if (!article) return;
  var saved = typeof docsSavedSelection === "function" ? docsSavedSelection(article) : null;
  if (saved && typeof docsRestoreSelection === "function") docsRestoreSelection(article, saved, false);
  if (typeof article.focus === "function") article.focus();
  if (saved && typeof docsRestoreSelection === "function") docsRestoreSelection(article, saved, false);
  var mark = docsInlineMarkCommand(command);
  var range = mark && typeof getSelectionCharacterOffsets === "function" ? getSelectionCharacterOffsets(article) : null;
  article.__docsPendingFormat = range && range.end > range.start
    ? { mark: mark, position: range.start, length: range.end - range.start }
    : null;
  var applied = false;
  try {
    gbFormat("styleWithCSS", true);
    var virtual = article.__docsVirtualCtrl;
    applied = virtual && typeof virtual.formatTransaction === "function" && !window.__docsVirtualFormatWrapped
      ? virtual.formatTransaction(function () { return gbFormat(command, value); })
      : gbFormat(command, value);
  } catch (e) {
    article.__docsPendingFormat = null;
    return;
  }
  if (applied === false) article.__docsPendingFormat = null;
  article.dispatchEvent(new Event("input", { bubbles: true }));
  if (saved && typeof docsRestoreSelection === "function") docsRestoreSelection(article, saved, false);
  if (typeof article.focus === "function") article.focus();
  if (saved && typeof docsRestoreSelection === "function") docsRestoreSelection(article, saved, false);
  if (typeof docsRememberSelection === "function") docsRememberSelection(article);
  docsSyncFormatState();
}

function docsApplyBlockStyle(tag) {
  if (!tag) return;
  docsFormat("formatBlock", "<" + tag + ">");
}

function docsNormalizeLegacyFontSize(article, ptValue) {
  if (!article) return;
  var markerSizes = {"7":1,"xxx-large":1,"48px":1,"36pt":1,"xx-large":1,"x-large":1,"-webkit-xxx-large":1};
  var fonts = article.querySelectorAll('font[size]');
  for (var i = 0; i < fonts.length; i++) {
    var f = fonts[i];
    var sz = f.getAttribute('size');
    if (sz !== '7' && !markerSizes[sz]) continue;
    var span = document.createElement('span');
    if (f.getAttribute('style')) span.setAttribute('style', f.getAttribute('style'));
    span.style.fontSize = ptValue + "pt";
    if (f.color && !span.style.color) span.style.color = f.color;
    if (f.face && !span.style.fontFamily) span.style.fontFamily = f.face;
    while (f.firstChild) span.appendChild(f.firstChild);
    if (f.parentNode) f.parentNode.replaceChild(span, f);
  }
  var spans = article.querySelectorAll('span[style*="font-size"]');
  for (var j = 0; j < spans.length; j++) {
    var sp = spans[j];
    var fs = sp.style.fontSize || "";
    if (markerSizes[fs] || fs === "xxx-large" || fs === "48px" || fs === "36pt") {
      sp.style.fontSize = ptValue + "pt";
    }
  }
}

function docsApplyFontSize(value) {
  if (!value) return;
  var raw = String(value).replace(/pt$/i, "").trim();
  var n = parseFloat(raw);
  if (!isFinite(n) || n <= 0) return;
  n = Math.round(n * 100) / 100;
  var article = getActiveArticle();
  if (!article) return;
  article.focus();
  var sel = window.getSelection ? window.getSelection() : null;
  if (!sel || sel.rangeCount === 0) return;
  var range = sel.getRangeAt(0);
  if (range.collapsed) {
    var sizeInput0 = document.getElementById("docFontSize") || (document.querySelector("#window-body-docs #docFontSize"));
    if (sizeInput0) sizeInput0.value = String(n);
    return;
  }
  try {
    var anc = range.commonAncestorContainer;
    var el = anc && anc.nodeType === 1 ? anc : (anc ? anc.parentNode : null);
    if (el && el !== article && article.contains(el)) {
      var er = document.createRange();
      er.selectNodeContents(el);
      if (range.compareBoundaryPoints(Range.START_TO_START, er) >= 0 &&
          range.compareBoundaryPoints(Range.END_TO_END, er) <= 0) {
        el.style.fontSize = n + "pt";
        var sizeInput1 = document.getElementById("docFontSize") || (document.querySelector("#window-body-docs #docFontSize"));
        if (sizeInput1) sizeInput1.value = String(n);
        article.dispatchEvent(new Event("input", { bubbles: true }));
        docsSyncFormatState();
        return;
      }
    }
  } catch (e0) { window.gbLogError ? gbLogError(e0, "docsApplyFontSize") : console.error("docsApplyFontSize", e0); }
  var span = document.createElement('span');
  span.style.fontSize = n + "pt";
  try {
    range.surroundContents(span);
  } catch (e) {
    try {
      var contents = range.extractContents();
      span.appendChild(contents);
      range.insertNode(span);
    } catch (e2) {
      return;
    }
  }
  try {
    var fonts = span.querySelectorAll('font[size]');
    for (var i = 0; i < fonts.length; i++) {
      var f = fonts[i];
      var inner = document.createElement('span');
      if (f.getAttribute('style')) inner.setAttribute('style', f.getAttribute('style'));
      if (f.face && !inner.style.fontFamily) inner.style.fontFamily = f.face;
      if (f.color && !inner.style.color) inner.style.color = f.color;
      while (f.firstChild) inner.appendChild(f.firstChild);
      if (f.parentNode) f.parentNode.replaceChild(inner, f);
    }
  } catch (e3) { window.gbLogError ? gbLogError(e3, "docsApplyFontSize") : console.error("docsApplyFontSize", e3); }
  try {
    var nr = document.createRange();
    nr.selectNodeContents(span);
    sel.removeAllRanges();
    sel.addRange(nr);
  } catch (e4) { window.gbLogError ? gbLogError(e4, "docsApplyFontSize") : console.error("docsApplyFontSize", e4); }
  var sizeInput = document.getElementById("docFontSize") || (document.querySelector("#window-body-docs #docFontSize"));
  if (sizeInput) sizeInput.value = String(n);
  article.dispatchEvent(new Event("input", { bubbles: true }));
  docsSyncFormatState();
}

function docsApplyFontFamily(value) {
  if (!value) return;
  var article = getActiveArticle();
  if (!article) return;
  article.focus();
  try {
    var sel = window.getSelection ? window.getSelection() : null;
    if (!sel || sel.rangeCount === 0) return;
    var range = sel.getRangeAt(0);
    if (range.collapsed) return;
    try {
      var anc = range.commonAncestorContainer;
      var el = anc && anc.nodeType === 1 ? anc : (anc ? anc.parentNode : null);
      if (el && el !== article && article.contains(el)) {
        var er = document.createRange();
        er.selectNodeContents(el);
        if (range.compareBoundaryPoints(Range.START_TO_START, er) >= 0 &&
            range.compareBoundaryPoints(Range.END_TO_END, er) <= 0) {
          el.style.fontFamily = value;
          article.dispatchEvent(new Event("input", { bubbles: true }));
          docsSyncFormatState();
          return;
        }
      }
    } catch (e0) { window.gbLogError ? gbLogError(e0, "docsApplyFontFamily") : console.error("docsApplyFontFamily", e0); }
    var span = document.createElement('span');
    span.style.fontFamily = value;
    try {
      range.surroundContents(span);
    } catch (e2) {
      var contents = range.extractContents();
      if (!contents || !contents.childNodes || !contents.childNodes.length) return;
      span.appendChild(contents);
      range.insertNode(span);
    }
    try {
      var fonts = span.querySelectorAll('font[face]');
      for (var i = 0; i < fonts.length; i++) {
        var f = fonts[i];
        var inner = document.createElement('span');
        if (f.getAttribute('style')) inner.setAttribute('style', f.getAttribute('style'));
        if (f.size && !inner.style.fontSize) inner.style.fontSize = '';
        if (f.color && !inner.style.color) inner.style.color = f.color;
        while (f.firstChild) inner.appendChild(f.firstChild);
        if (f.parentNode) f.parentNode.replaceChild(inner, f);
      }
    } catch (e4) { window.gbLogError ? gbLogError(e4, "docsApplyFontFamily") : console.error("docsApplyFontFamily", e4); }
    var nr = document.createRange();
    nr.selectNodeContents(span);
    sel.removeAllRanges();
    sel.addRange(nr);
  } catch (e3) {
    return;
  }
  article.dispatchEvent(new Event("input", { bubbles: true }));
  docsSyncFormatState();
}

function docsSyncFormatState() {
  var host = document.getElementById("window-body-docs") || document;
  var buttons = host.querySelectorAll("[data-cmd]");
  for (var i = 0; i < buttons.length; i++) {
    var command = buttons[i].getAttribute("data-cmd");
    var active = false;
    try {
      active = document.queryCommandState(command);
    } catch (e) {
      active = false;
    }
    buttons[i].setAttribute("aria-pressed", active ? "true" : "false");
  }
}

function bindFormatToolbar(host) {
  var scope = host || document;
  if (!scope.__gbFormatBound) {
    scope.__gbFormatBound = true;
    scope.addEventListener("click", function (event) {
      var button = event.target.closest ? event.target.closest("[data-cmd]") : null;
      if (!button || !scope.contains(button)) return;
      event.preventDefault();
      docsFormat(button.getAttribute("data-cmd"));
    });
    scope.addEventListener("mousedown", function (event) {
      var control = event.target && event.target.closest ? event.target.closest("button,select,input,[data-cmd],[data-gb-color-for]") : null;
      if (!control || !scope.contains(control) || !control.closest(".docs-toolbar")) return;
      var article = getActiveArticle();
      if (article && typeof docsRememberSelection === "function") docsRememberSelection(article);
      if (control.tagName !== "SELECT" && control.tagName !== "INPUT" && event.preventDefault) event.preventDefault();
    }, true);
    scope.addEventListener("change", function (event) {
      if (!event.target || !event.target.closest || !event.target.closest(".docs-toolbar")) return;
      var article = getActiveArticle();
      var saved = article && article.__docsLastSelection;
      if (saved && typeof docsRestoreSelection === "function") docsRestoreSelection(article, saved, false);
    }, true);
    var color = scope.querySelector("#fmtColor");
    if (color) {
      var colorTrigger = scope.querySelector('[data-gb-color-for="fmtColor"]');
      if (window.GBColorPicker) window.GBColorPicker.enhance(color, { trigger: colorTrigger });
      color.addEventListener("gb-color-commit", function () { docsFormat("foreColor", color.value); });
      color.addEventListener("change", function () { if (!color._gbColorEnhanced) docsFormat("foreColor", color.value); });
    }
    var highlight = scope.querySelector("#fmtHighlight");
    if (highlight) {
      var highlightTrigger = scope.querySelector('[data-gb-color-for="fmtHighlight"]');
      if (window.GBColorPicker) window.GBColorPicker.enhance(highlight, { trigger: highlightTrigger });
      highlight.addEventListener("gb-color-commit", function () { docsFormat("hiliteColor", highlight.value); });
      highlight.addEventListener("change", function () { if (!highlight._gbColorEnhanced) docsFormat("hiliteColor", highlight.value); });
    }
    scope.addEventListener("keyup", docsSyncFormatState);
    scope.addEventListener("mouseup", docsSyncFormatState);
    // #3675 — the toolbar advertises Ctrl+B / Ctrl+I / Ctrl+U; handle them
    // directly so the command works even when the browser does not map the
    // native contenteditable shortcut.
    scope.addEventListener("keydown", function (event) {
      if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
      if (!event.target || event.target.isContentEditable !== true) return;
      if (window.GBKeyboard && !window.GBKeyboard.commandAllowed(event, { editor: true })) return;
      var key = String(event.key || "").toLowerCase();
      var command = key === "b" ? "bold" : key === "i" ? "italic" : key === "u" ? "underline" : "";
      if (!command) return;
      event.preventDefault();
      event.stopPropagation();
      docsFormat(command);
    });
  }
  document.addEventListener("selectionchange", function () {
    var article = getActiveArticle();
    if (!article) return;
    var selection = window.getSelection();
    if (selection && selection.rangeCount > 0 && article.contains(selection.anchorNode)) {
      docsSyncFormatState();
    }
  });
}
window.bindFormatToolbar = bindFormatToolbar;
window.docsFormat = docsFormat;
window.docsSyncFormatState = docsSyncFormatState;
window.docsApplyBlockStyle = docsApplyBlockStyle;
window.docsApplyFontSize = docsApplyFontSize;
window.docsApplyFontFamily = docsApplyFontFamily;

function insertHeaderFooterZone(kind) {
  var article = getActiveArticle();
  if (!article) return;
  article.focus();
  var zone = document.createElement("div");
  zone.className = kind === "header" ? "docs-header-zone" : "docs-footer-zone";
  zone.contentEditable = "true";
  zone.dataset.zoneKind = kind;
  zone.setAttribute("data-placeholder", kind === "header" ? "Cabeçalho — clique para editar" : "Rodapé — clique para editar");
  if (!zone.textContent) zone.textContent = zone.getAttribute("data-placeholder");
  if (kind === "header") article.insertBefore(zone, article.firstChild);
  else article.appendChild(zone);
  scheduleSave(article.dataset.docId, article.innerHTML);
}

function openHeaderFooterModal() {
  var host = document.getElementById("docs-modal-container");
  if (!host) return;
  host.innerHTML = [
    "<div class=\"docs-modal\" id=\"docs-hf-modal\" style=\"position:fixed;inset:0;background:var(--id-overlay);display:flex;align-items:center;justify-content:center;z-index:var(--z-system);\">",
    "<div style=\"background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-control);width:520px;max-width:90vw;padding:20px;color:var(--id-ink);display:flex;flex-direction:column;gap:14px;\">",
    "<h3 style=\"margin:0;font-size: var(--id-text-base);\">Cabeçalho e Rodapé</h3>",
    "<label style=\"font-size: var(--id-text-xs);color:var(--id-muted);\">Cabeçalho (aparece no topo de cada página)<input id=\"hf-header\" type=\"text\" placeholder=\"Cabeçalho...\" style=\"width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);color:var(--id-ink);border-radius: var(--id-radius-sm);margin-top:4px;\"/></label>",
    "<label style=\"font-size: var(--id-text-xs);color:var(--id-muted);\">Rodapé (aparece no final de cada página)<input id=\"hf-footer\" type=\"text\" placeholder=\"Rodapé...\" style=\"width:100%;padding:8px;background:var(--id-paper);border:1px solid var(--id-line);color:var(--id-ink);border-radius: var(--id-radius-sm);margin-top:4px;\"/></label>",
    "<div style=\"display:flex;gap:8px;justify-content:flex-end;\">",
    "<button id=\"hf-cancel\" type=\"button\" style=\"background:var(--id-fill);color:var(--id-ink);border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;\">" + (window.gbT ? window.gbT("action-cancel", "Cancel") : "Cancel") + "</button>",
    "<button id=\"hf-apply\" type=\"button\" style=\"background:var(--id-accent);color:white;border:none;padding:8px 14px;border-radius: var(--id-radius-sm);cursor:pointer;font-weight:600;\">" + (window.gbT ? window.gbT("action-apply", "Apply") : "Apply") + "</button>",
    "</div></div></div>"
  ].join("");
  document.getElementById("hf-cancel").onclick = function () { host.innerHTML = ""; };
  document.getElementById("hf-apply").onclick = function () {
    var header = document.getElementById("hf-header").value || "";
    var footer = document.getElementById("hf-footer").value || "";
    var article = getActiveArticle();
    if (!article) { host.innerHTML = ""; return; }
    var h = article.querySelector(".docs-header-zone");
    var f = article.querySelector(".docs-footer-zone");
    // An empty field must not erase the page-numbering template written by
    // the Document structure panel (#3433). Typing custom text replaces the
    // template, so the numbering marker is dropped instead of lying about it.
    var keepHeaderNumbering = !header && h && !!h.getAttribute("data-gb-page-numbering");
    var keepFooterNumbering = !footer && f && !!f.getAttribute("data-gb-page-numbering");
    if (keepHeaderNumbering) header = h.textContent;
    if (keepFooterNumbering) footer = f.textContent;
    if (!h) { h = document.createElement("div"); h.className = "docs-header-zone"; h.contentEditable = "true"; article.insertBefore(h, article.firstChild); }
    h.textContent = header;
    if (!f) { f = document.createElement("div"); f.className = "docs-footer-zone"; f.contentEditable = "true"; article.appendChild(f); }
    f.textContent = footer;
    if (h.getAttribute("data-gb-page-numbering") && !keepHeaderNumbering) {
      h.removeAttribute("data-gb-page-numbering");
      h.removeAttribute("data-gb-page-start");
    }
    if (f.getAttribute("data-gb-page-numbering") && !keepFooterNumbering) {
      f.removeAttribute("data-gb-page-numbering");
      f.removeAttribute("data-gb-page-start");
    }
    scheduleSave(article.dataset.docId, article.innerHTML);
    host.innerHTML = "";
  };
}

if (!window.__gbDocsAiHook) {
  window.__gbDocsAiHook = true;
  document.addEventListener("htmx:afterRequest", function (event) {
    var detail = event.detail || {};
    var path = (detail.pathInfo && detail.pathInfo.requestPath) || "";
    if (path.indexOf("/api/docs/ai/") !== 0 || !detail.successful) return;
    var textResp = "";
    try {
      var data = JSON.parse(detail.xhr.responseText);
      textResp = data.result === "unavailable" && data.error
        ? data.error
        : (data.content || data.response || data.text || data.result || "");
    } catch (error) {
      textResp = detail.xhr.responseText;
    }
    // #3848 — the decoded response belongs to the surface that issued the
    // request. Resolve that surface's own target; never fall back to a global
    // result id, which is the sidebar's panel when both surfaces are open.
    var origin = detail.elt;
    if (origin && document.contains && !document.contains(origin)) return;
    var target = detail.target;
    if (!target || !target.id || target.id.indexOf("ai-result-") !== 0) {
      var holder = origin && origin.closest ? origin.closest("[hx-target]") : null;
      var selector = holder ? holder.getAttribute("hx-target") : "";
      target = selector ? document.querySelector(selector) : null;
    }
    if (!target || !target.id || target.id.indexOf("ai-result-") !== 0) return;
    if (document.contains && !document.contains(target)) return;
    var surface = origin && origin.closest
      ? origin.closest(".dc-modal, .dc-panel")
      : null;
    if (surface && !surface.contains(target)) return;
    target.textContent = textResp;
  });
}

// #3847 — the sidebar AI panel used to submit the literal action ("custom")
// baked into hx-vals and sent the instruction the user typed as `selected_text`,
// so the model never saw the edit. Read the live instruction control again at
// submit: the edited text is the prompt, whitespace-only text is refused before
// transport, and the value is sent whole (no slicing or truncation).
if (!window.__gbDocsAiPanelHook) {
  window.__gbDocsAiPanelHook = true;
  document.addEventListener("click", function (event) {
    var button = event.target && event.target.closest
      ? event.target.closest('button[type="submit"]')
      : null;
    if (!button) return;
    var form = button.closest ? button.closest("form") : null;
    if (!form || form.getAttribute("hx-post") !== "/api/docs/ai/custom") return;
    var field = form.querySelector
      ? form.querySelector('textarea[name="prompt"], input[name="prompt"]')
      : null;
    if (!field || String(field.value || "").trim()) return;
    if (event.preventDefault) event.preventDefault();
    docsAiPanelRefuseEmpty(form, field);
  });

  document.addEventListener("htmx:configRequest", function (event) {
    var detail = event.detail || {};
    var path = detail.path || (detail.pathInfo && detail.pathInfo.requestPath) || "";
    if (path !== "/api/docs/ai/custom") return;
    var form = detail.elt && detail.elt.tagName === "FORM"
      ? detail.elt
      : (detail.elt && detail.elt.closest ? detail.elt.closest("form") : null);
    if (!form || !form.querySelector) return;
    var field = form.querySelector('textarea[name="prompt"], input[name="prompt"]');
    if (!field) return;
    var parameters = detail.parameters || (detail.parameters = {});
    var instruction = String(field.value == null ? "" : field.value).trim();
    if (!instruction) {
      if (event.preventDefault) event.preventDefault();
      delete parameters.prompt;
      delete parameters.command;
      docsAiPanelRefuseEmpty(form, field);
      return;
    }
    // The live textarea is the sole instruction: overwrite the action literal
    // htmx merged from hx-vals and keep the full edited text.
    parameters.prompt = instruction;
    delete parameters.command;
  });
}

function docsAiPanelResult(form) {
  var panel = form && form.closest ? form.closest("#ai-panel") : null;
  return (panel && panel.querySelector ? panel.querySelector("#ai-result-panel") : null) ||
    (form && form.parentNode && form.parentNode.querySelector
      ? form.parentNode.querySelector("#ai-result-panel")
      : null);
}

function docsAiPanelRefuseEmpty(form, field) {
  if (field && field.focus) field.focus();
  var target = docsAiPanelResult(form);
  if (!target) return;
  target.setAttribute("role", "alert");
  target.setAttribute("aria-live", "assertive");
  target.textContent = window.gbT
    ? window.gbT("docs-ai-prompt-required", "Write an instruction before asking the AI.")
    : "Write an instruction before asking the AI.";
}

"use strict";

/*
 * #3830 — Insert link / Insert image dialog.
 *
 * The compose window is a native `dialog` opened with `showModal()`. A
 * GBModal prompt appends its backdrop to `document.body`, outside that dialog,
 * so the browser makes it inert: the field and its buttons sit behind the
 * composer and taps land in the message instead.
 *
 * This module owns the behaviour of one in-dialog form, appended inside
 * `#compose-modal` (and therefore in the top layer with the composer).
 * 02f_insert_dialog_form.js owns its markup and tokens. The original editor
 * selection is cloned when the dialog opens, so focusing the address field
 * never loses where the link or image belongs.
 *
 * Contract:
 *   GBMailInsertDialog.open("link"|"image") -> true when the form is shown
 *   GBMailInsertDialog.close()              -> dismiss without changing mail
 *   window.insertLink() / window.insertImage() are the toolbar entry points.
 */
(function (window, document) {
  if (window.GBMailInsertDialog) return;

  var active = null;

  function tr(key, fallback) {
    return typeof window.gbT === "function"
      ? window.gbT(key, fallback)
      : fallback;
  }

  function editor() {
    return document.getElementById("compose-body");
  }

  function currentSelection() {
    try {
      return typeof window.getSelection === "function" ? window.getSelection() : null;
    } catch (error) {
      return null;
    }
  }

  /* #3830 — the composer is a modal <dialog> in the browser top layer. The
   * form must live in the dialog that owns the editor, exactly like the
   * recipient suggestion panel (#3818); a layer on <body> is inert beneath it. */
  function ownerDialog(node) {
    for (var current = node; current && current.nodeType === 1; current = current.parentNode) {
      if (String(current.tagName || "").toLowerCase() === "dialog") return current;
    }
    return document.getElementById("compose-modal");
  }

  function isInside(host, node) {
    if (!host || !node) return false;
    if (node === host) return true;
    if (typeof host.contains === "function") return host.contains(node);
    return false;
  }

  function endOfEditor(host) {
    if (!host || typeof document.createRange !== "function") return null;
    try {
      var range = document.createRange();
      range.selectNodeContents(host);
      range.collapse(false);
      return range;
    } catch (error) {
      return null;
    }
  }

  function rangeAfter(node) {
    if (!node || typeof document.createRange !== "function") return null;
    try {
      var range = document.createRange();
      range.setStartAfter(node);
      range.collapse(true);
      return range;
    } catch (error) {
      return null;
    }
  }

  /* The composer is a contenteditable: clicking the toolbar may move focus but
   * the editor selection usually survives. Clone it when it is inside the
   * message; otherwise fall back to the end of the message. */
  function saveSelection(host) {
    var selection = currentSelection();
    if (selection && selection.rangeCount) {
      try {
        var range = selection.getRangeAt(0);
        if (isInside(host, range.commonAncestorContainer) ||
            isInside(host, range.startContainer)) {
          return { range: range.cloneRange(), collapsed: range.collapsed };
        }
      } catch (error) {
        /* fall through to the end-of-message range */
      }
    }
    var end = endOfEditor(host);
    return end ? { range: end, collapsed: true } : null;
  }

  function focusEditor(host, range) {
    if (!host) return;
    try {
      if (typeof host.focus === "function") host.focus();
    } catch (error) {
      /* focus is best effort */
    }
    if (!range) return;
    var selection = currentSelection();
    if (!selection) return;
    try {
      if (typeof selection.removeAllRanges === "function") selection.removeAllRanges();
      if (typeof selection.addRange === "function") selection.addRange(range);
    } catch (error) {
      /* selection restoration is best effort */
    }
  }

  function normalizeUrl(raw, kind) {
    var value = String(raw == null ? "" : raw).trim();
    if (!value || value.length > 2048) return null;
    // Reject raw whitespace/control characters and markup delimiters. A URL
    // with spaces has to be encoded before it is inserted.
    if (/[\u0000-\u0020\u007f<>"'`]/.test(value)) return null;
    if (value.indexOf("//") === 0) value = "https:" + value;
    var match = /^([a-z][a-z0-9+.-]*):/i.exec(value);
    if (!match) return null;
    var scheme = match[1].toLowerCase();
    var allowed = kind === "image"
      ? ["http", "https"]
      : ["http", "https", "mailto", "tel"];
    if (allowed.indexOf(scheme) < 0) return null;
    var rest = value.slice(match[0].length);
    if ((scheme === "http" || scheme === "https") && rest.indexOf("//") !== 0) {
      return null;
    }
    if (scheme === "http" || scheme === "https") {
      var host = rest.slice(2).split(/[/?#]/)[0];
      if (!host || host.indexOf(".") < 0) return null;
    } else if (!rest) {
      return null;
    }
    // Where a URL constructor exists, let it confirm the address as well.
    if (typeof window.URL === "function") {
      try {
        var parsed = new window.URL(value);
        var protocol = String(parsed.protocol || "").replace(/:$/, "").toLowerCase();
        if (allowed.indexOf(protocol) < 0) return null;
      } catch (error) {
        return null;
      }
    }
    return value;
  }

  function hideError() {
    if (!active || !active.error) return;
    active.error.textContent = "";
    active.error.hidden = true;
    if (active.urlInput) active.urlInput.setAttribute("aria-invalid", "false");
  }

  function showError(message) {
    if (!active || !active.error) return;
    active.error.textContent = message || tr("error-validation-url", "Please enter a valid URL.");
    active.error.hidden = false;
    if (active.urlInput) {
      active.urlInput.setAttribute("aria-invalid", "true");
      try {
        if (typeof active.urlInput.focus === "function") active.urlInput.focus();
        if (typeof active.urlInput.select === "function") active.urlInput.select();
      } catch (error) {
        /* focus is best effort */
      }
    }
  }

  function close(options) {
    if (!active) return;
    var dialog = active;
    active = null;
    if (dialog.layer && dialog.layer.parentNode) {
      dialog.layer.parentNode.removeChild(dialog.layer);
    }
    if (options && options.restoreFocus === false) return;
    focusEditor(dialog.editor, (options && options.range) || dialog.range);
  }

  function insertAtRange(host, range, node, kind) {
    try {
      if (range) {
        if (kind === "image" && range.collapsed === false) {
          // An image replaces a text selection, just like a paste of one image.
          range.collapse(false);
        }
        if (range.collapsed) {
          range.insertNode(node);
          return true;
        }
        try {
          range.surroundContents(node);
          return true;
        } catch (error) {
          var contents = range.extractContents();
          node.appendChild(contents);
          range.insertNode(node);
          return true;
        }
      }
    } catch (error) {
      /* fall back to appending below */
    }
    try {
      host.appendChild(node);
      return true;
    } catch (error) {
      return false;
    }
  }

  function notifyInput(host) {
    if (!host || typeof host.dispatchEvent !== "function" ||
        typeof window.Event !== "function") {
      return;
    }
    try {
      host.dispatchEvent(new window.Event("input", { bubbles: true }));
    } catch (error) {
      /* input notification is best effort */
    }
  }

  function buildLink(value, keepSelection) {
    var link = document.createElement("a");
    link.setAttribute("href", value);
    link.setAttribute("target", "_blank");
    link.setAttribute("rel", "noopener noreferrer");
    if (!keepSelection) {
      var text = active && active.textInput
        ? String(active.textInput.value || "").trim()
        : "";
      link.textContent = text || value;
    }
    return link;
  }

  function buildImage(value) {
    var image = document.createElement("img");
    image.setAttribute("src", value);
    image.setAttribute("alt", active && active.textInput
      ? String(active.textInput.value || "").trim()
      : "");
    image.setAttribute("style", "max-inline-size:100%;block-size:auto;");
    image.style.maxWidth = "100%";
    return image;
  }

  function submit() {
    if (!active) return;
    var dialog = active;
    var value = normalizeUrl(dialog.urlInput.value, dialog.kind);
    if (!value) {
      showError();
      return;
    }
    var hadSelection = !!(dialog.range && dialog.range.collapsed === false);
    var node = dialog.kind === "image"
      ? buildImage(value)
      : buildLink(value, hadSelection);
    var inserted = insertAtRange(dialog.editor, dialog.range, node, dialog.kind);
    if (!inserted) {
      showError(tr("error-unexpected", "An unexpected error occurred. Please try again."));
      return;
    }
    // When the address form covered selected text, the optional text field is
    // an editable label for the new link. An empty field keeps the selection.
    if (hadSelection && dialog.kind === "link") {
      var label = String(dialog.textInput.value || "").trim();
      if (label) node.textContent = label;
    }
    notifyInput(dialog.editor);
    var caret = rangeAfter(node) || dialog.range || endOfEditor(dialog.editor);
    close({ restoreFocus: true, range: caret });
  }

  function dismiss() {
    close({ restoreFocus: true });
  }

  function open(kind) {
    kind = kind === "image" ? "image" : "link";
    var hostEditor = editor();
    if (!hostEditor) return false;
    if (active) {
      if (active.kind === kind) {
        try { active.urlInput.focus(); } catch (error) { /* best effort */ }
        return true;
      }
      close({ restoreFocus: false });
    }
    var saved = saveSelection(hostEditor);
    if (!saved) return false;
    var factory = window.GBMailInsertDialogForm;
    if (!factory || typeof factory.create !== "function") return false;
    var modal = ownerDialog(hostEditor);
    var host = modal || document.body;
    if (!host) return false;

    var stale = document.getElementById("mail-insert-dialog");
    if (stale && stale.parentNode) stale.parentNode.removeChild(stale);

    var selectedText = "";
    if (kind === "link" && !saved.collapsed &&
        typeof saved.range.toString === "function") {
      selectedText = saved.range.toString();
    }
    var ui = factory.create(kind, selectedText);
    var layer = ui.layer;
    var form = ui.form;
    var urlInput = ui.urlInput;
    var textInput = ui.textInput;
    var error = ui.error;
    var cancelBtn = ui.cancelBtn;
    var confirmBtn = ui.confirmBtn;

    active = {
      kind: kind,
      editor: hostEditor,
      range: saved.range,
      layer: layer,
      form: form,
      urlInput: urlInput,
      textInput: textInput,
      error: error,
    };

    urlInput.addEventListener("input", hideError);
    form.addEventListener("submit", function (event) {
      if (event && typeof event.preventDefault === "function") event.preventDefault();
      submit();
    });
    cancelBtn.addEventListener("click", function (event) {
      if (event && typeof event.preventDefault === "function") event.preventDefault();
      dismiss();
    });
    layer.addEventListener("mousedown", function (event) {
      if (event && event.target === layer) dismiss();
    });
    // Capture Escape before it reaches anything else, and stop it from
    // closing the composer itself. Keep Tab inside the form as well, because
    // the composer controls behind the overlay stay focusable in a dialog.
    form.addEventListener("keydown", function (event) {
      if (!event) return;
      if (event.key === "Escape") {
        if (typeof event.preventDefault === "function") event.preventDefault();
        if (typeof event.stopPropagation === "function") event.stopPropagation();
        dismiss();
        return;
      }
      if (event.key !== "Tab") return;
      var order = [urlInput, textInput, cancelBtn, confirmBtn];
      var index = order.indexOf(document.activeElement);
      if (index < 0) index = event.shiftKey ? 0 : order.length - 1;
      var next = event.shiftKey ? (index - 1 + order.length) % order.length : (index + 1) % order.length;
      if (typeof event.preventDefault === "function") event.preventDefault();
      try {
        order[next].focus();
      } catch (error) {
        /* focus is best effort */
      }
    }, true);
    // A native dialog closes on Escape through a `cancel` event; keep the
    // composer open and dismiss only this form.
    if (modal && modal.__mailInsertCancelBound !== true &&
        typeof modal.addEventListener === "function") {
      modal.__mailInsertCancelBound = true;
      modal.addEventListener("cancel", function (event) {
        if (!active) return;
        if (event && typeof event.preventDefault === "function") event.preventDefault();
        if (event && typeof event.stopPropagation === "function") event.stopPropagation();
        dismiss();
      });
      // If the composer is minimised or discarded while the form is open, drop
      // the form too; otherwise it would reappear with the next composer.
      modal.addEventListener("close", function () {
        if (active) close({ restoreFocus: false });
      });
    }

    host.appendChild(layer);
    try {
      urlInput.focus();
      if (typeof urlInput.select === "function") urlInput.select();
    } catch (error) {
      /* focus is best effort */
    }
    return true;
  }

  window.GBMailInsertDialog = {
    open: open,
    close: close,
    normalizeUrl: normalizeUrl,
  };
  // The toolbar markup calls these globals directly (`onclick="insertLink()"`).
  window.insertLink = function () { return open("link"); };
  window.insertImage = function () { return open("image"); };
})(window, document);

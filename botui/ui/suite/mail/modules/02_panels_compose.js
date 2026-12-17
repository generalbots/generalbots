
  function openTemplates(){var m=document.getElementById("templates-modal");if(m&&m.showModal)m.showModal();}
  function closeTemplates(){var m=document.getElementById("templates-modal");if(m&&m.close)m.close();}
  function openSignatures(){var m=document.getElementById("signatures-modal");if(m&&m.showModal)m.showModal();}
  function closeSignatures(){var m=document.getElementById("signatures-modal");if(m&&m.close)m.close();}
  function openRules(){var m=document.getElementById("rules-modal");if(m&&m.showModal)m.showModal();}
  function closeRules(){var m=document.getElementById("rules-modal");if(m&&m.close)m.close();}
  function openAutoResponder(){var m=document.getElementById("autoresponder-modal");if(m&&m.showModal)m.showModal();}
  function closeAutoResponder(){var m=document.getElementById("autoresponder-modal");if(m&&m.close)m.close();}
  function saveAutoResponder() {
    var form = document.getElementById("autoresponder-form");
    if (!form) return;
    var responder = window.GBMailAutoResponder;
    if (!responder || typeof responder.save !== "function") return;
    return responder.save(form);
  }
  function openLabelManager(){var m=document.getElementById("labels-modal");if(m&&m.showModal)m.showModal();}
  function toggleSelectAll(checkbox) {
    var items = document.querySelectorAll('.mail-item input[type="checkbox"]');
    items.forEach(function (item) {
      item.checked = checkbox.checked;
      if (checkbox.checked) selectedEmails.add(item.dataset.id);
      else selectedEmails.delete(item.dataset.id);
    });
    updateBulkActions();
  }
  function updateBulkActions() {
    var bulkBar = document.getElementById("bulk-actions");
    if (!bulkBar) return;
    var count = selectedEmails.size;
    if (bulkBar.style && typeof bulkBar.style.removeProperty === "function") bulkBar.style.removeProperty("display");
    else if (bulkBar.style) bulkBar.style.display = "";
    bulkBar.hidden = count === 0;
    var commands = bulkBar.querySelectorAll("button");
    for (var i = 0; i < commands.length; i += 1) commands[i].disabled = count === 0;
    var countEl = bulkBar.querySelector(".selected-count");
    if (countEl) {
      countEl.textContent = typeof window.mailT === "function"
        ? window.mailT("mail-count-selected", "{count} selected", { count: count })
        : count + " selected";
    }
  }
  function mailClearSelection() {
    var checked = typeof document.querySelector === "function" ? document.querySelector("#mail-list .mail-item-checkbox:checked") : null;
    var origin = checked && checked.closest ? checked.closest(".mail-item") : null;
    selectedEmails.clear();
    var boxes = document.querySelectorAll("#mail-list .mail-item-checkbox");
    for (var i = 0; i < boxes.length; i += 1) boxes[i].checked = false;
    updateBulkActions();
    if (origin && document.contains && document.contains(origin) && typeof origin.focus === "function") { origin.focus(); return; }
    var list = document.getElementById("mail-list");
    if (list && typeof list.focus === "function") list.focus();
  }
  window.updateBulkActions = updateBulkActions;
  window.mailClearSelection = mailClearSelection;
  function refreshMailList() {
    var folderEl = document.querySelector('[data-folder="' + currentFolder + '"]');
    if (folderEl && typeof htmx !== "undefined") {
      htmx.trigger(folderEl, "click");
      return;
    }
    var boot = window.GBMailBoot;
    if (boot && typeof boot.start === "function") {
      boot.start({ force: true, folder: currentFolder || "inbox" });
      return;
    }
    var status = document.getElementById("mail-status");
    if (status) {
      status.textContent = typeof window.gbT === "function"
        ? window.gbT("mail-refresh-unavailable", "Unable to refresh emails. Please try again.")
        : "Unable to refresh emails. Please try again.";
    }
  }

  /* #4284 — inserting the default signature must explain failures and missing
   * signatures inside the active composer, preserve the draft/selection and
   * ignore late responses from a composer that was closed or reopened. */
  var signatureRequestSerial = 0;
  var lastSignatureSelection = null;
  function composeTr(key, fallback) { return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback; }
  function resetSignatureInsertionState() {
    signatureRequestSerial += 1;
    lastSignatureSelection = null;
    var status = document.getElementById("compose-status");
    if (!status) return;
    clearStatusNode(status);
    if (typeof status.removeAttribute === "function") status.removeAttribute("data-signature-status");
  }
  window.resetSignatureInsertionState = resetSignatureInsertionState;
  function composeSelection() {
    if (typeof window.getSelection === "function") return window.getSelection();
    if (document && typeof document.getSelection === "function") return document.getSelection();
    return null;
  }
  function nodeInBody(node, body) {
    if (!node || !body) return false;
    if (node === body) return true;
    if (typeof body.contains === "function") { try { return body.contains(node); } catch (e) {} }
    var cur = node;
    while (cur) { if (cur === body) return true; cur = cur.parentNode; }
    return false;
  }
  function saveComposeSelection(body) {
    var selection = composeSelection();
    if (!selection || !selection.rangeCount) return null;
    var range = selection.getRangeAt(0);
    if (!range || !nodeInBody(range.startContainer, body) || !nodeInBody(range.endContainer, body)) return null;
    if (typeof range.cloneRange === "function") {
      try { return range.cloneRange(); } catch (e) {}
    }
    return range;
  }
  function restoreComposeSelection(selection, range) {
    if (!selection || !range) return;
    try {
      if (typeof selection.addRange === "function") {
        if (typeof selection.removeAllRanges === "function") selection.removeAllRanges();
        selection.addRange(range);
      } else if (typeof range.setStart === "function" && typeof range.startContainer !== "undefined") {
        range.setStart(range.startContainer, range.startOffset);
        range.setEnd(range.endContainer, range.endOffset);
      }
    } catch (e) {}
  }
  function composeSessionToken() { return typeof window.__mailComposeSession === "number" ? window.__mailComposeSession : 0; }
  function signatureRequestIsCurrent(requestId, session, body) {
    if (requestId !== signatureRequestSerial) return false;
    if (composeSessionToken() !== session) return false;
    if (document.getElementById("compose-body") !== body) return false;
    var modal = document.getElementById("compose-modal");
    if (modal && typeof modal.open === "boolean" && !modal.open) return false;
    return true;
  }
  function readSignaturePayload(response) {
    if (!response) return Promise.resolve({ kind: "error" });
    var status = typeof response.status === "number" ? response.status : 200;
    if (status === 404) return Promise.resolve({ kind: "none" });
    if (status < 200 || status >= 300 || response.ok === false) return Promise.resolve({ kind: "error" });
    if (typeof response.json !== "function") return Promise.resolve({ kind: "error" });
    return Promise.resolve().then(function () { return response.json(); }).then(function (data) {
      if (!data || typeof data !== "object" || Array.isArray(data)) return { kind: "error" };
      if (data.signature === null) return { kind: "none" };
      if (data.signature !== undefined && (typeof data.signature !== "object" || Array.isArray(data.signature))) {
        return { kind: "error" };
      }
      var signature = data.signature && typeof data.signature === "object" ? data.signature : data;
      if (!signature.content_html || !String(signature.content_html).trim()) {
        return signature.error || signature.error_code || data.error || data.error_code
          ? { kind: "error" }
          : { kind: "none" };
      }
      return { kind: "valid", signature: signature };
    }, function () { return { kind: "error" }; });
  }
  function clearStatusNode(node) {
    if (!node) return;
    if (typeof node.replaceChildren === "function") { try { node.replaceChildren(); } catch (e) {} }
    var list = node.childNodes || node.children || [];
    while (list.length && typeof node.removeChild === "function") node.removeChild(list[0]);
    if (node.textContent) node.textContent = "";
  }
  function signatureRetryButton() {
    var button = document.createElement("button");
    button.type = "button";
    button.className = "btn-link mail-signature-retry";
    button.setAttribute("data-mail-signature-retry", "1");
    var label = composeTr("action-retry", "Retry");
    button.setAttribute("aria-label", label);
    button.setAttribute("title", label);
    button.textContent = label;
    var retry = function (event) {
      if (event && typeof event.preventDefault === "function") event.preventDefault();
      if (lastSignatureSelection) restoreComposeSelection(composeSelection(), lastSignatureSelection);
      insertSignature();
    };
    if (typeof button.addEventListener === "function") button.addEventListener("click", retry);
    else button.onclick = retry;
    return button;
  }
  function showSignatureStatus(message, kind) {
    var status = document.getElementById("compose-status");
    if (status) {
      clearStatusNode(status);
      if (typeof status.setAttribute === "function") {
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
      }
      status.textContent = message || "";
      if (message) {
        status.setAttribute("data-signature-status", kind || "error");
        if (typeof status.appendChild === "function") status.appendChild(signatureRetryButton());
      } else if (typeof status.removeAttribute === "function") {
        status.removeAttribute("data-signature-status");
      }
    }
    if (message && typeof window.showNotification === "function") {
      try { window.showNotification(message, kind === "none" ? "warning" : "error"); } catch (e) {}
    }
  }
  function removeSignatureContent(body) {
    function clean(node) {
      var list = Array.prototype.slice.call(node.childNodes || node.children || []);
      list.forEach(function (child) {
        if (child.nodeType !== 1) return;
        var isSignature = typeof child.getAttribute === "function" && child.getAttribute("data-gb-signature") !== null;
        var isSeparator = typeof child.getAttribute === "function" && child.getAttribute("data-gb-signature-separator") !== null;
        if (isSignature || isSeparator) {
          if (child.parentNode) child.parentNode.removeChild(child);
          return;
        }
        clean(child);
      });
    }
    clean(body);
  }
  function addSignatureToBody(body, sig) {
    removeSignatureContent(body);
    var clean = window.GBMailSanitize
      ? window.GBMailSanitize.html(sig.content_html)
      : "";
    var holder = document.createElement("div");
    holder.setAttribute("data-gb-signature", "1");
    holder.innerHTML = clean;
    var separator = document.createElement("br");
    separator.setAttribute("data-gb-signature-separator", "1");
    body.appendChild(separator);
    body.appendChild(holder);
  }
  function insertSignature() {
    var body = document.getElementById("compose-body");
    if (!body) return Promise.resolve(false);
    var requestId = ++signatureRequestSerial;
    var session = composeSessionToken();
    var selection = composeSelection();
    var savedSelection = saveComposeSelection(body);
    if (savedSelection) lastSignatureSelection = savedSelection;
    var hasFetch = typeof window.fetch === "function" || typeof fetch === "function";
    if (!hasFetch) {
      showSignatureStatus(composeTr("mail-signature-load-failed", "The signature could not be loaded."), "error");
      if (typeof body.focus === "function") body.focus();
      restoreComposeSelection(composeSelection() || selection, savedSelection);
      return Promise.resolve(false);
    }
    return Promise.resolve()
      .then(function () {
        if (typeof window.fetch === "function") return window.fetch("/api/email/signatures/default");
        return fetch("/api/email/signatures/default");
      })
      .then(function (response) { return readSignaturePayload(response); })
      .then(function (result) {
        if (!signatureRequestIsCurrent(requestId, session, body)) return false;
        if (result.kind === "valid") {
          addSignatureToBody(body, result.signature);
          showSignatureStatus("");
          if (typeof body.focus === "function") body.focus();
          restoreComposeSelection(composeSelection() || selection, savedSelection);
          return true;
        }
        var message = result.kind === "none"
          ? composeTr("mail-signature-none", "No default signature is set. Choose a default in Signatures, then insert it again.")
          : composeTr("mail-signature-load-failed", "The signature could not be loaded.");
        showSignatureStatus(message, result.kind === "none" ? "none" : "error");
        if (typeof body.focus === "function") body.focus();
        restoreComposeSelection(composeSelection() || selection, savedSelection);
        return false;
      })
      .catch(function () {
        if (!signatureRequestIsCurrent(requestId, session, body)) return false;
        showSignatureStatus(composeTr("mail-signature-load-failed", "The signature could not be loaded."), "error");
        if (typeof body.focus === "function") body.focus();
        restoreComposeSelection(composeSelection() || selection, savedSelection);
        return false;
      });
  }
  function showTemplateSelector() { openTemplates(); }
  function pendingAttachments() {
    if (window.GBMailDraftAttachments && typeof window.GBMailDraftAttachments.files === "function") return window.GBMailDraftAttachments.files();
    if (!Array.isArray(window.__mailPendingAttachments)) window.__mailPendingAttachments = [];
    return window.__mailPendingAttachments;
  }
  function inlineId() { return "inline-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 8); }
  function toggleInline(file, chip) {
    var body = document.getElementById("compose-body");
    if (!file || !body) return;
    if (file.__inlineCid) {
      var node = body.querySelector('img[data-inline-cid="' + file.__inlineCid + '"]');
      if (node && node.parentNode) node.parentNode.removeChild(node);
      delete file.__inlineCid;
      chip.classList.remove("is-inline");
      return;
    }
    var cid = inlineId();
    file.__inlineCid = cid;
    var image = document.createElement("img");
    image.setAttribute("src", "cid:" + cid);
    image.setAttribute("data-inline-cid", cid);
    image.setAttribute("alt", file.name);
    image.style.maxWidth = "100%";
    body.appendChild(image);
    chip.classList.add("is-inline");
    body.focus();
  }
  function addAttachmentChip(file) {
    var container = document.getElementById("compose-attachments");
    if (!container || !file) return;
    var chip = document.createElement("div");
    chip.className = "attachment-chip";
    var name = document.createElement("span");
    name.textContent = file.name;
    var remove = document.createElement("button");
    remove.type = "button";
    remove.textContent = "\u00d7";
    remove.setAttribute("aria-label", typeof window.gbT === "function" ? window.gbT("mail-remove-attachment", "Remove attachment") : "Remove attachment");
    remove.onclick = function () {
      var pending = pendingAttachments();
      var index = pending.indexOf(file);
      if (index >= 0) pending.splice(index, 1);
      if (file.__inlineCid) {
        var image = document.querySelector('#compose-body img[data-inline-cid="' + file.__inlineCid + '"]');
        if (image && image.parentNode) image.parentNode.removeChild(image);
      }
      chip.remove();
    };
    chip.appendChild(name);
    if (file.type && file.type.indexOf("image/") === 0) {
      var inline = document.createElement("button");
      inline.type = "button";
      inline.className = "attachment-inline";
      inline.textContent = typeof window.gbT === "function" ? window.gbT("mail-attachment-inline", "Inline") : "Inline";
      inline.setAttribute("aria-pressed", "false");
      inline.onclick = function () {
        toggleInline(file, chip);
        inline.setAttribute("aria-pressed", file.__inlineCid ? "true" : "false");
      };
      chip.appendChild(inline);
    }
    chip.appendChild(remove);
    container.appendChild(chip);
    if (file) file.__mailChip = chip;
    return chip;
  }
  window.mailAddAttachmentChip = addAttachmentChip;
  function attachFile() {
    var input = document.createElement("input");
    input.type = "file";
    input.multiple = true;
    input.onchange = function (e) {
      var files = Array.from(e.target.files || []);
      if (window.GBMailDraftAttachments && typeof window.GBMailDraftAttachments.add === "function") {
        window.GBMailDraftAttachments.add(files);
        return;
      }
      var pending = pendingAttachments();
      files.forEach(function (file) { pending.push(file); addAttachmentChip(file); });
    };
    input.click();
  }
  function insertLink() {
    if (window.GBMailInsertDialog && typeof window.GBMailInsertDialog.open === "function") return window.GBMailInsertDialog.open("link");
    return false;
  }
  function insertImage() {
    if (window.GBMailInsertDialog && typeof window.GBMailInsertDialog.open === "function") return window.GBMailInsertDialog.open("image");
    return false;
  }
  var composeClosePending = false;
  function requestCloseCompose() {
    if (composeClosePending) return;
    var restore = window.GBMailDraftRestore;
    var hasWork = !!(restore && typeof restore.inProgress === "function" && restore.inProgress());
    if (!hasWork) { closeCompose(); return; }
    var modal = window.GBModal;
    if (!modal || typeof modal.confirm !== "function") { closeCompose(); return; }
    composeClosePending = true;
    Promise.resolve(modal.confirm(
      composeTr("mail-compose-discard-message",
        "This closes the composer and removes the recipient, subject, text and attachments you have not sent, including the copy kept on this device."),
      {
        title: composeTr("mail-compose-discard-title", "Discard this draft?"),
        confirmLabel: composeTr("mail-compose-discard-confirm", "Discard draft"),
        cancelLabel: composeTr("mail-compose-discard-cancel", "Keep editing"),
        destructive: true
      }
    )).then(function (confirmed) {
      composeClosePending = false;
      if (!confirmed) return;
      if (window.GBMailDrafts && typeof window.GBMailDrafts.discard === "function") { window.GBMailDrafts.discard(); return; }
      closeCompose();
    }, function () { composeClosePending = false; });
  }
  function composeNestedDismissalOpen() {
    return !!(document.getElementById("mail-insert-dialog") || document.querySelector(".recipient-move-menu"));
  }
  function bindComposeDismiss() {
    var modal = document.getElementById("compose-modal");
    if (!modal || modal.getAttribute("data-dismiss-bound") === "1") return;
    modal.setAttribute("data-dismiss-bound", "1");
    modal.addEventListener("cancel", function (event) {
      if (composeNestedDismissalOpen()) return;
      if (event && typeof event.preventDefault === "function") event.preventDefault();
      requestCloseCompose();
    });
    modal.addEventListener("close", function () {
      window.__mailComposeSession = (window.__mailComposeSession || 0) + 1;
      resetSignatureInsertionState();
      var opener = window.__mailComposeOpener;
      window.__mailComposeOpener = null;
      if (opener && typeof opener.focus === "function" && document.contains(opener)) opener.focus();
    });
  }
  window.requestCloseCompose = requestCloseCompose;
  document.addEventListener("DOMContentLoaded", bindComposeDismiss);
  document.addEventListener("htmx:afterSwap", bindComposeDismiss);
  if (document.readyState !== "loading") bindComposeDismiss();
  function saveDraft() {
    if (window.GBMailDrafts && typeof window.GBMailDrafts.save === "function") return window.GBMailDrafts.save(true);
    return Promise.resolve(false);
  }
  function createNewTemplate(){var m=document.getElementById("new-template-modal");if(m&&m.showModal)m.showModal();}
  function createNewSignature() {
    if (window.GBSignatureEditor && typeof window.GBSignatureEditor.open === "function") { window.GBSignatureEditor.open(); return; }
    var modal = document.getElementById("new-signature-modal");
    if (modal && modal.showModal) modal.showModal();
  }
  function createNewRule(){var m=document.getElementById("new-rule-modal");if(m&&m.showModal)m.showModal();}

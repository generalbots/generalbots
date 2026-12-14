
  function openTemplates() {
    var modal = document.getElementById("templates-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
  }

  function closeTemplates() {
    var modal = document.getElementById("templates-modal");
    if (modal && modal.close) {
      modal.close();
    }
  }

  function openSignatures() {
    var modal = document.getElementById("signatures-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
  }

  function closeSignatures() {
    var modal = document.getElementById("signatures-modal");
    if (modal && modal.close) {
      modal.close();
    }
  }

  function openRules() {
    var modal = document.getElementById("rules-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
  }

  function closeRules() {
    var modal = document.getElementById("rules-modal");
    if (modal && modal.close) {
      modal.close();
    }
  }

  function openAutoResponder() {
    var modal = document.getElementById("autoresponder-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
  }

  function closeAutoResponder() {
    var modal = document.getElementById("autoresponder-modal");
    if (modal && modal.close) {
      modal.close();
    }
  }

  function saveAutoResponder() {
    var form = document.getElementById("autoresponder-form");
    if (form && typeof htmx !== "undefined") {
      htmx.trigger(form, "submit");
    }
    closeAutoResponder();
    if (typeof window.showNotification === "function") {
      window.showNotification("Auto-reply settings saved", "success");
    }
  }

  function openLabelManager() {
    var modal = document.getElementById("labels-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
  }

  function toggleSelectAll(checkbox) {
    var items = document.querySelectorAll('.mail-item input[type="checkbox"]');
    items.forEach(function (item) {
      item.checked = checkbox.checked;
      if (checkbox.checked) {
        selectedEmails.add(item.dataset.id);
      } else {
        selectedEmails.delete(item.dataset.id);
      }
    });
    updateBulkActions();
  }

  /* #3751 — one selection state owns visibility, count and command
   * availability. `hidden` is the switch (CSS gives it !important), never an
   * inline `display` that can disagree with it. At zero selection the bar is
   * gone and every command is disabled, so a stray tap cannot archive,
   * delete or mark anything. */
  function updateBulkActions() {
    var bulkBar = document.getElementById("bulk-actions");
    if (!bulkBar) return;
    var count = selectedEmails.size;
    if (bulkBar.style && typeof bulkBar.style.removeProperty === "function") {
      bulkBar.style.removeProperty("display");
    } else if (bulkBar.style) {
      bulkBar.style.display = "";
    }
    bulkBar.hidden = count === 0;
    var commands = bulkBar.querySelectorAll("button");
    for (var i = 0; i < commands.length; i += 1) {
      commands[i].disabled = count === 0;
    }
    var countEl = bulkBar.querySelector(".selected-count");
    if (countEl) {
      countEl.textContent = typeof window.mailT === "function"
        ? window.mailT("mail-count-selected", "{count} selected", { count: count })
        : count + " selected";
    }
  }

  /* Clear returns focus to the row the selection started on, so keyboard and
   * screen-reader users are not dropped at the top of the document. */
  function mailClearSelection() {
    var checked = typeof document.querySelector === "function"
      ? document.querySelector("#mail-list .mail-item-checkbox:checked")
      : null;
    var origin = checked && checked.closest ? checked.closest(".mail-item") : null;
    selectedEmails.clear();
    var boxes = document.querySelectorAll("#mail-list .mail-item-checkbox");
    for (var i = 0; i < boxes.length; i += 1) boxes[i].checked = false;
    updateBulkActions();
    if (origin && document.contains && document.contains(origin) && typeof origin.focus === "function") {
      origin.focus();
      return;
    }
    var list = document.getElementById("mail-list");
    if (list && typeof list.focus === "function") list.focus();
  }

  window.updateBulkActions = updateBulkActions;
  window.mailClearSelection = mailClearSelection;

  function refreshMailList() {
    var folderEl = document.querySelector(
      '[data-folder="' + currentFolder + '"]',
    );
    if (folderEl && typeof htmx !== "undefined") {
      htmx.trigger(folderEl, "click");
    }
  }

  function insertSignature() {
    fetch("/api/email/signatures/default")
      .then(function (r) {
        return r.json();
      })
      .then(function (sig) {
        if (!sig || !sig.content_html) return;
        var body = document.getElementById("compose-body");
        if (!body) return;
        // #3484 — a reopened draft or a second click must not stack a copy.
        var existing = body.querySelector("[data-gb-signature]");
        if (existing && existing.parentNode) existing.parentNode.removeChild(existing);
        var clean = window.GBMailSanitize
          ? window.GBMailSanitize.html(sig.content_html)
          : "";
        var holder = document.createElement("div");
        holder.setAttribute("data-gb-signature", "1");
        holder.innerHTML = clean;
        body.appendChild(document.createElement("br"));
        body.appendChild(holder);
        body.focus();
      })
      .catch(function (e) {
        console.warn("Failed to load signature:", e);
      });
  }

  function showTemplateSelector() {
    openTemplates();
  }

  function pendingAttachments() {
    if (!Array.isArray(window.__mailPendingAttachments)) {
      window.__mailPendingAttachments = [];
    }
    return window.__mailPendingAttachments;
  }

  function inlineId() {
    return "inline-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 8);
  }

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

  // Shared with the draft restore path, so a reopened attachment appears with
  // the same controls (remove, and inline for an image).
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
    remove.setAttribute(
      "aria-label",
      typeof window.gbT === "function"
        ? window.gbT("mail-remove-attachment", "Remove attachment")
        : "Remove attachment"
    );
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
      inline.textContent = typeof window.gbT === "function"
        ? window.gbT("mail-attachment-inline", "Inline")
        : "Inline";
      inline.setAttribute("aria-pressed", "false");
      inline.onclick = function () {
        toggleInline(file, chip);
        inline.setAttribute("aria-pressed", file.__inlineCid ? "true" : "false");
      };
      chip.appendChild(inline);
    }
    chip.appendChild(remove);
    container.appendChild(chip);
  }

  window.mailAddAttachmentChip = addAttachmentChip;

  function attachFile() {
    var input = document.createElement("input");
    input.type = "file";
    input.multiple = true;
    input.onchange = function (e) {
      var files = Array.from(e.target.files || []);
      var pending = pendingAttachments();
      files.forEach(function (file) {
        pending.push(file);
        addAttachmentChip(file);
      });
    };
    input.click();
  }

  function insertLink() {
    var modal = window.GBModal;
    if (!modal || typeof modal.prompt !== "function") {
      return;
    }
    var selection = window.getSelection();
    var savedRange = null;
    if (selection && selection.rangeCount) {
      savedRange = selection.getRangeAt(0).cloneRange();
    }
    modal.prompt("Enter URL:", "https://", "Insert link", function (url) {
      if (!url) {
        return;
      }
      var sel = window.getSelection();
      var range = savedRange;
      if (!range && sel && sel.rangeCount) {
        range = sel.getRangeAt(0).cloneRange();
      }
      if (!range) {
        return;
      }
      var a = document.createElement("a");
      a.href = url;
      a.target = "_blank";
      a.rel = "noopener noreferrer";
      if (range.collapsed) {
        a.textContent = url;
        range.insertNode(a);
      } else {
        try {
          range.surroundContents(a);
        } catch (e) {
          var contents = range.extractContents();
          a.appendChild(contents);
          range.insertNode(a);
        }
      }
      var body = document.getElementById("compose-body");
      if (body) {
        body.focus();
      }
    });
  }

  function insertImage() {
    var modal = window.GBModal;
    if (!modal || typeof modal.prompt !== "function") {
      return;
    }
    var selection = window.getSelection();
    var savedRange = null;
    if (selection && selection.rangeCount) {
      savedRange = selection.getRangeAt(0).cloneRange();
    }
    modal.prompt("Enter image URL:", "https://", "Insert image", function (url) {
      if (!url) {
        return;
      }
      var sel = window.getSelection();
      var range = savedRange;
      if (!range && sel && sel.rangeCount) {
        range = sel.getRangeAt(0).cloneRange();
      }
      if (!range) {
        return;
      }
      var img = document.createElement("img");
      img.src = url;
      img.style.maxWidth = "100%";
      range.insertNode(img);
      var body = document.getElementById("compose-body");
      if (body) {
        body.focus();
      }
    });
  }

  function saveDraft() {
    if (window.GBMailDrafts && typeof window.GBMailDrafts.save === "function") {
      return window.GBMailDrafts.save(true);
    }
    return Promise.resolve(false);
  }

  function createNewTemplate() {
    var modal = document.getElementById("new-template-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
  }

  function createNewSignature() {
    if (window.GBSignatureEditor && typeof window.GBSignatureEditor.open === "function") {
      window.GBSignatureEditor.open();
      return;
    }
    var modal = document.getElementById("new-signature-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
  }

  function createNewRule() {
    var modal = document.getElementById("new-rule-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
  }

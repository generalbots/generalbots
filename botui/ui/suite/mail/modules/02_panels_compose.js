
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

  function updateBulkActions() {
    var bulkBar = document.getElementById("bulk-actions");
    if (bulkBar) {
      if (selectedEmails.size > 0) {
        bulkBar.style.display = "flex";
        var countEl = bulkBar.querySelector(".selected-count");
        if (countEl) {
          countEl.textContent = selectedEmails.size + " selected";
        }
      } else {
        bulkBar.style.display = "none";
      }
    }
  }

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
        if (sig.content_html) {
          var body = document.getElementById("compose-body");
          if (body) {
            var clean = window.GBMailSanitize
              ? window.GBMailSanitize.html(sig.content_html)
              : "";
            body.innerHTML += "<br><br>" + clean;
          }
        }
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

  function attachFile() {
    var input = document.createElement("input");
    input.type = "file";
    input.multiple = true;
    input.onchange = function (e) {
      var files = Array.from(e.target.files || []);
      var container = document.getElementById("compose-attachments");
      var pending = pendingAttachments();
      files.forEach(function (file) {
        pending.push(file);
        if (!container) return;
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
          var index = pending.indexOf(file);
          if (index >= 0) pending.splice(index, 1);
          chip.remove();
        };
        chip.appendChild(name);
        chip.appendChild(remove);
        container.appendChild(chip);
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
    prepareSubmit();
    var form = document.getElementById("compose-form");
    if (!form) return;
    var field = function (name) {
      var input = form.querySelector('[name="' + name + '"]');
      return input ? String(input.value || "") : "";
    };
    var hiddenBody = document.getElementById("compose-body-hidden");
    var accountId = field("account_id") ||
      (typeof currentAccountId === "function" ? currentAccountId() : "");
    if (!accountId) {
      if (typeof mailStatus === "function") {
        mailStatus(mailT("mail-ui-no-account", "No mail account is selected."), "error");
      }
      return;
    }
    var payload = {
      account_id: accountId,
      to: field("to"),
      cc: field("cc"),
      bcc: field("bcc"),
      subject: field("subject"),
      body_html: hiddenBody ? String(hiddenBody.value || "") : "",
    };
    var draftId = form.getAttribute("data-draft-id");
    if (draftId) payload.draft_id = draftId;

    function post(data) {
      var headers = { "Content-Type": "application/json" };
      if (typeof mailAuthHeaders === "function" && typeof mailSuiteToken === "function") {
        Object.assign(headers, mailAuthHeaders(mailSuiteToken()));
      }
      return fetch("/api/email/draft", {
        method: "POST",
        headers: headers,
        credentials: "same-origin",
        body: JSON.stringify(data),
      });
    }
    function announce(message, kind) {
      if (typeof mailStatus === "function") mailStatus(message, kind);
    }
    // #3362 — a version conflict is not a connectivity failure. Keep the text
    // in the composer and retry the same body as a new copy.
    function asCopy() {
      var copy = Object.assign({}, payload);
      delete copy.draft_id;
      return post(copy).then(function (resp) {
        if (!resp.ok) throw { status: resp.status };
        return resp.json().catch(function () { return {}; });
      }).then(function (row) {
        if (row && row.draft_id) form.setAttribute("data-draft-id", row.draft_id);
        announce(mailT("mail-draft-saved-copy", "Draft saved as a copy."), "success");
        return { copied: true };
      });
    }

    return post(payload).then(function (resp) {
      if (resp.status === 409) return asCopy();
      if (!resp.ok) throw { status: resp.status };
      return resp.json().catch(function () { return {}; });
    }).then(function (row) {
      if (row && row.copied) return;
      if (row && row.draft_id) form.setAttribute("data-draft-id", row.draft_id);
      announce(mailT("mail-draft-saved", "Draft saved"), "success");
    }).catch(function (error) {
      var status = error && error.status;
      if (status === 409) {
        announce(mailT("mail-draft-conflict", "This draft changed elsewhere. Your text is kept; save it as a copy."), "error");
      } else if (!status) {
        announce(mailT("mail-draft-offline", "Could not reach the server. Your text is kept; try again."), "error");
      } else {
        announce(mailT("mail-draft-not-saved", "The draft was not saved ({error}). Your text is kept.", { error: status }), "error");
      }
    });
  }

  function createNewTemplate() {
    var modal = document.getElementById("new-template-modal");
    if (modal && modal.showModal) {
      modal.showModal();
    }
  }

  function createNewSignature() {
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

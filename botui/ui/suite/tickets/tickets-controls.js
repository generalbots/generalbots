"use strict";

// #4781 — ticket MVP controls: triage (status/priority/category/assignee/due
// date/tags/KB links), canned responses, comment attachments and KB links in
// the reply editor. Server-rendered case markup stays the single source of the
// record; this module only adds the editing affordances and posts JSON to the
// existing REST routes.
(function (window) {
  if (window.GBTicketsControls) return;

  var MAX_ATTACHMENTS = 5;
  var MAX_ATTACHMENT_BYTES = 2 * 1024 * 1024;
  var attachmentsByTicket = {};
  var catalogPromise = null;

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function ticketWriteHeaders(headers) {
    var out = Object.assign({}, headers || {});
    if (!out["X-CSRF-Token"] && !out["x-csrf-token"]) {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match && match[1]) {
        try { out["X-CSRF-Token"] = decodeURIComponent(match[1]); }
        catch (_error) { out["X-CSRF-Token"] = match[1]; }
      }
    }
    return out;
  }

  function fetchJson(url) {
    return fetch(url, {
      method: "GET",
      credentials: "same-origin",
      headers: { "Accept": "application/json" }
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json();
    });
  }

  function safeList(promise) {
    return promise.then(function (items) {
      return Array.isArray(items) ? items : [];
    }, function () {
      return [];
    });
  }

  function loadCatalogs() {
    if (!catalogPromise) {
      catalogPromise = Promise.all([
        safeList(fetchJson("/api/tickets/categories")),
        safeList(fetchJson("/api/tickets/tags")),
        safeList(fetchJson("/api/tickets/canned")),
        safeList(fetchJson("/api/tickets/kb"))
      ]).then(function (values) {
        return {
          categories: values[0],
          tags: values[1],
          canned: values[2],
          kb: values[3]
        };
      });
    }
    return catalogPromise;
  }

  function statusOptions() {
    return [
      { value: "open", key: "tickets-status-open", label: "Open" },
      { value: "pending", key: "tickets-pending", label: "Pending" },
      { value: "in_progress", key: "tickets-status-in-progress", label: "In progress" },
      { value: "resolved", key: "tickets-resolved", label: "Resolved" },
      { value: "closed", key: "tickets-status-closed", label: "Closed" }
    ];
  }

  function priorityOptions() {
    return [
      { value: "low", key: "tickets-priority-low", label: "Low" },
      { value: "medium", key: "tickets-priority-medium", label: "Medium" },
      { value: "high", key: "tickets-priority-high", label: "High" },
      { value: "urgent", key: "tickets-priority-urgent", label: "Urgent" }
    ];
  }

  function categoryLabel(value) {
    var map = {
      Technical: ["tickets-category-technical", "Technical"],
      Billing: ["tickets-category-billing", "Billing"],
      General: ["tickets-category-general", "General"],
      "Feature Request": ["tickets-category-feature", "Feature Request"]
    };
    var entry = map[value];
    return entry ? t(entry[0], entry[1]) : value;
  }

  function optionTags(list, selected) {
    return list.map(function (item) {
      return '<option value="' + esc(item.value) + '"' +
        (item.value === selected ? " selected" : "") + ">" +
        esc(t(item.key, item.label)) + "</option>";
    }).join("");
  }

  function triageMarkup(ticket, catalogs) {
    var statuses = optionTags(statusOptions(), ticket.status || "open");
    var priorities = optionTags(priorityOptions(), ticket.priority || "medium");
    var categoryNames = ["", "Technical", "Billing", "General", "Feature Request"];
    catalogs.categories.forEach(function (category) {
      if (category && category.name && categoryNames.indexOf(category.name) < 0) {
        categoryNames.push(category.name);
      }
    });
    if (ticket.category && categoryNames.indexOf(ticket.category) < 0) {
      categoryNames.push(ticket.category);
    }
    var categories = categoryNames.map(function (name) {
      return '<option value="' + esc(name) + '"' +
        (String(name) === String(ticket.category || "") ? " selected" : "") + ">" +
        esc(name ? categoryLabel(name) : t("tickets-category-none", "No category")) + "</option>";
    }).join("");
    var tags = Array.isArray(ticket.tags)
      ? ticket.tags.filter(function (tag) { return !!tag; }).join(", ") : "";
    var tagList = catalogs.tags.map(function (tag) {
      return '<option value="' + esc(tag && tag.name ? tag.name : "") + '"></option>';
    }).join("");
    var kbLinks = ticket.custom_fields && Array.isArray(ticket.custom_fields.kb_links)
      ? ticket.custom_fields.kb_links : [];
    var selectedKb = {};
    kbLinks.forEach(function (link) { if (link && link.id) selectedKb[link.id] = true; });
    var kbOptions = catalogs.kb.map(function (article) {
      return '<option value="' + esc(article.id) + '"' +
        (selectedKb[article.id] ? " selected" : "") + ">" +
        esc(article.title || article.id) + "</option>";
    }).join("");
    var due = ticket.due_date ? String(ticket.due_date).slice(0, 10) : "";
    return '<section class="ticket-triage-controls" aria-label="' +
      esc(t("tickets-triage", "Triage")) + '">' +
      '<h3>' + esc(t("tickets-triage", "Triage")) + "</h3>" +
      '<form class="ticket-triage-form">' +
      '<div class="ticket-control-grid">' +
      field("tickets-change-status", "Status", '<select name="status">' + statuses + "</select>") +
      field("tickets-change-priority", "Priority", '<select name="priority">' + priorities + "</select>") +
      field("tickets-change-category", "Category", '<select name="category">' + categories + "</select>") +
      field("tickets-assignee", "Assignee",
        '<input type="text" name="assignee" autocomplete="off" placeholder="' +
        esc(t("tickets-assignee-placeholder", "Email or username")) + '"/>') +
      field("tickets-due-date", "Due date",
        '<input type="date" name="due_date" value="' + esc(due) + '"/>') +
      field("tickets-tags", "Tags",
        '<input type="text" name="tags" list="ticket-tag-options" autocomplete="off" value="' +
        esc(tags) + '" placeholder="' + esc(t("tickets-tags-placeholder", "Comma-separated tags")) + '"/>' +
        '<datalist id="ticket-tag-options">' + tagList + "</datalist>") +
      "</div>" +
      '<div class="ticket-control-kb">' +
      '<label>' + esc(t("tickets-kb-links", "Knowledge base links")) + "</label>" +
      '<select name="kb_article_ids" multiple size="3">' + kbOptions + "</select>" +
      "</div>" +
      '<div class="ticket-control-actions">' +
      '<button type="submit" class="btn btn-primary btn-sm">' +
      esc(t("tickets-save-changes", "Save changes")) + "</button>" +
      '<span class="ticket-control-status" role="status" aria-live="polite"></span>' +
      "</div></form></section>";
  }

  function field(key, fallback, control) {
    return '<label class="ticket-control-field"><span data-i18n="' + esc(key) + '">' +
      esc(t(key, fallback)) + "</span>" + control + "</label>";
  }

  function bindTriage(detail, ticketId) {
    var form = detail.querySelector(".ticket-triage-form");
    if (!form) return;
    form.addEventListener("submit", function (event) {
      event.preventDefault();
      var button = form.querySelector('button[type="submit"]');
      var status = form.querySelector(".ticket-control-status");
      var assignee = String(form.elements.assignee.value || "").trim();
      var kbSelect = form.elements.kb_article_ids;
      var kbIds = kbSelect
        ? Array.prototype.filter.call(kbSelect.options, function (option) {
          return option.selected;
        }).map(function (option) { return option.value; })
        : [];
      var body = {
        status: form.elements.status.value,
        priority: form.elements.priority.value,
        category: form.elements.category.value,
        due_date: form.elements.due_date.value,
        tags: form.elements.tags.value
      };
      if (kbSelect && kbSelect.options.length) body.kb_article_ids = kbIds;
      if (button) button.disabled = true;
      function request(url, method, payload) {
        return fetch(url, {
          method: method,
          credentials: "same-origin",
          headers: ticketWriteHeaders({ "Content-Type": "application/json", "Accept": "application/json" }),
          body: JSON.stringify(payload)
        }).then(function (response) {
          if (!response.ok) throw new Error("HTTP " + response.status);
          return response;
        });
      }
      request("/api/tickets/" + ticketId, "PUT", body).then(function () {
        if (!assignee) return null;
        return request("/api/tickets/" + ticketId + "/assign", "PUT", { assignee: assignee });
      }).then(function () {
        if (status) status.textContent = t("tickets-saved", "Saved");
        refreshCase(ticketId);
      }, function (error) {
        if (status) status.textContent = t("tickets-save-failed", "Could not save changes");
        if (window.gbLogError) window.gbLogError(error, "saveTicketTriage");
      }).finally(function () {
        if (button) button.disabled = false;
      });
    });
  }

  function refreshCase(ticketId) {
    if (window.GBTicketsPane && typeof window.GBTicketsPane.refreshCase === "function") {
      window.GBTicketsPane.refreshCase(ticketId);
      return;
    }
    if (window.htmx) window.htmx.ajax("GET", "/api/ui/tickets/" + ticketId, "#ticket-detail");
    if (typeof window.refreshTicketsList === "function") window.refreshTicketsList();
  }

  function getAttachments(ticketId) {
    return attachmentsByTicket[ticketId] ? attachmentsByTicket[ticketId].slice() : [];
  }

  function clearAttachments(ticketId) {
    delete attachmentsByTicket[ticketId];
    var form = document.querySelector("#ticket-detail .comment-form");
    if (!form || form.dataset.ticketId !== ticketId) return;
    var host = form.querySelector(".ticket-attachment-list");
    if (host) host.replaceChildren();
  }

  function renderAttachmentList(form, ticketId) {
    var host = form.querySelector(".ticket-attachment-list");
    if (!host) return;
    var items = getAttachments(ticketId);
    host.innerHTML = items.map(function (item, index) {
      return '<span class="ticket-attachment-chip">' + esc(item.name) +
        '<button type="button" data-remove-attachment="' + index + '" aria-label="' +
        esc(t("tickets-attachment-remove", "Remove attachment")) + '">×</button></span>';
    }).join("");
    host.querySelectorAll("[data-remove-attachment]").forEach(function (button) {
      button.addEventListener("click", function () {
        var list = attachmentsByTicket[ticketId] || [];
        list.splice(Number(button.dataset.removeAttachment), 1);
        attachmentsByTicket[ticketId] = list;
        renderAttachmentList(form, ticketId);
      });
    });
  }

  function bindCompose(detail, ticketId, catalogs) {
    var form = detail.querySelector(".comment-form");
    if (!form || form.dataset.composeBound === "true") return;
    form.dataset.composeBound = "true";
    var textarea = form.querySelector("textarea");
    if (!textarea) return;
    var tools = document.createElement("div");
    tools.className = "ticket-compose-tools";
    var cannedOptions = catalogs.canned.map(function (response) {
      return '<option value="' + esc(response.id) + '">' +
        esc(response.title || response.shortcut || response.id) + "</option>";
    }).join("");
    var kbOptions = catalogs.kb.map(function (article) {
      return '<option value="' + esc(article.id) + '">' +
        esc(article.title || article.id) + "</option>";
    }).join("");
    tools.innerHTML =
      '<label class="ticket-compose-field"><span data-i18n="tickets-canned">Canned response</span>' +
      '<select class="ticket-canned-select"><option value="">' +
      esc(t("tickets-canned-select", "Insert canned response...")) + "</option>" +
      cannedOptions + "</select></label>" +
      '<label class="ticket-compose-field"><span data-i18n="tickets-kb-insert-label">Link KB article</span>' +
      '<select class="ticket-kb-select"><option value="">' +
      esc(t("tickets-kb-insert", "Insert KB article link...")) + "</option>" +
      kbOptions + "</select></label>" +
      '<label class="ticket-compose-field ticket-compose-files"><span data-i18n="tickets-attach-files">Attach files</span>' +
      '<input type="file" class="ticket-attachment-input" multiple/></label>' +
      '<div class="ticket-attachment-list" aria-live="polite"></div>' +
      '<span class="ticket-attachment-status" role="status" aria-live="polite"></span>';
    form.insertBefore(tools, textarea);
    var canned = tools.querySelector(".ticket-canned-select");
    canned.addEventListener("change", function () {
      var id = canned.value;
      if (!id) return;
      var response = null;
      catalogs.canned.forEach(function (item) { if (item.id === id) response = item; });
      if (response && response.content) {
        var current = String(textarea.value || "");
        textarea.value = current.trim() ? current.replace(/\s*$/, "") + "\n\n" + response.content : response.content;
        textarea.dispatchEvent(new Event("input", { bubbles: true }));
        textarea.focus();
      }
      canned.value = "";
    });
    var kbSelect = tools.querySelector(".ticket-kb-select");
    kbSelect.addEventListener("change", function () {
      var id = kbSelect.value;
      if (!id) return;
      var article = null;
      catalogs.kb.forEach(function (item) { if (item.id === id) article = item; });
      if (article) {
        var link = "[" + (article.title || id) + "](/api/ui/tickets/kb/" + id + ")";
        var current = String(textarea.value || "");
        textarea.value = current.trim() ? current.replace(/\s*$/, "") + "\n\n" + link : link;
        textarea.dispatchEvent(new Event("input", { bubbles: true }));
        textarea.focus();
      }
      kbSelect.value = "";
    });
    var input = tools.querySelector(".ticket-attachment-input");
    var status = tools.querySelector(".ticket-attachment-status");
    input.addEventListener("change", function () {
      var files = Array.prototype.slice.call(input.files || []);
      if (!files.length) return;
      var list = attachmentsByTicket[ticketId] || [];
      files.forEach(function (file) {
        if (list.length >= MAX_ATTACHMENTS) {
          status.textContent = t("tickets-attachment-limit", "At most 5 attachments are allowed");
          return;
        }
        if (file.size > MAX_ATTACHMENT_BYTES) {
          status.textContent = t("tickets-attachment-too-large", "File is too large (max 2 MB)");
          return;
        }
        var reader = new FileReader();
        reader.onload = function () {
          list.push({
            name: file.name,
            content_type: file.type || "application/octet-stream",
            size: file.size,
            url: String(reader.result || ""),
            kind: "file"
          });
          attachmentsByTicket[ticketId] = list;
          status.textContent = "";
          renderAttachmentList(form, ticketId);
        };
        reader.onerror = function () {
          status.textContent = t("tickets-attachment-failed", "Could not read the file");
        };
        reader.readAsDataURL(file);
      });
      input.value = "";
    });
    renderAttachmentList(form, ticketId);
  }

  function enhance() {
    var detail = document.querySelector("#ticket-detail .ticket-detail");
    if (!detail || detail.dataset.controlsBound === "true") return;
    var ticketId = detail.dataset.ticketId;
    if (!ticketId) return;
    detail.dataset.controlsBound = "true";
    Promise.all([fetchJson("/api/tickets/" + ticketId), loadCatalogs()]).then(function (values) {
      var ticket = values[0];
      var catalogs = values[1];
      if (!detail.isConnected) return;
      if (!detail.querySelector(".ticket-triage-controls")) {
        var host = document.createElement("div");
        host.className = "ticket-triage-host";
        host.innerHTML = triageMarkup(ticket, catalogs);
        var actions = detail.querySelector(".ticket-detail-actions");
        if (actions && actions.parentNode) actions.parentNode.insertBefore(host, actions);
        else detail.appendChild(host);
        bindTriage(host, ticketId);
      }
      bindCompose(detail, ticketId, catalogs);
      if (window.i18n && window.i18n.translatePage) window.i18n.translatePage();
    }, function (error) {
      detail.dataset.controlsBound = "";
      if (window.gbLogError) window.gbLogError(error, "enhanceTicketDetail");
    });
  }

  function safely(name, fn) {
    try {
      fn();
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, name);
    }
  }

  document.body.addEventListener("htmx:afterSwap", function (event) {
    var target = event && event.detail && event.detail.target;
    if (target && target.id === "ticket-detail") safely("enhanceTicketDetail", enhance);
  });

  if (document.querySelector("#ticket-detail .ticket-detail")) {
    safely("enhanceTicketDetail", enhance);
  }

  window.GBTicketsControls = {
    enhance: enhance,
    getAttachments: getAttachments,
    clearAttachments: clearAttachments
  };
})(window);

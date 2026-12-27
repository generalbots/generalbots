"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  var CATEGORIES = ["app", "infra", "finance", "hr", "legal", "marketing", "service",
    "channel", "device", "document", "partner", "portal", "llm", "other"];
  var STATUSES = ["active", "archived", "expired"];
  var ENVIRONMENTS = ["prod", "staging", "dev", "test"];

  function option(value, label, selected) {
    return '<option value="' + Vault.esc(value) + '"' + (selected ? " selected" : "") + ">" +
      Vault.esc(label) + "</option>";
  }

  Vault.fillFilters = function () {
    var category = document.getElementById("vault-category");
    var status = document.getElementById("vault-status");
    var environment = document.getElementById("vault-environment");
    if (category) {
      category.innerHTML = option("", Vault.t("vault-filter-all", "All categories"), true) +
        CATEGORIES.map(function (value) {
          return option(value, Vault.categoryLabel(value), false);
        }).join("");
    }
    if (status) {
      status.innerHTML = option("", Vault.t("vault-filter-all", "All statuses"), true) +
        STATUSES.map(function (value) {
          return option(value, Vault.statusLabel(value), false);
        }).join("");
    }
    if (environment) {
      environment.innerHTML = option("", Vault.t("vault-filter-all", "All environments"), true) +
        ENVIRONMENTS.map(function (value) {
          return option(value, Vault.environmentLabel(value), false);
        }).join("");
    }
  };

  Vault.renderHealth = function (health) {
    var box = document.getElementById("vault-health");
    var text = document.getElementById("vault-health-text");
    var banner = document.getElementById("vault-banner");
    var state = health && health.state ? health.state : "unreachable";
    if (box) box.setAttribute("data-state", state);
    if (text) {
      text.textContent = state === "ok"
        ? Vault.t("vault-health-ok", "Vault is reachable")
        : state === "sealed"
          ? Vault.t("vault-health-sealed", "Vault is sealed")
          : Vault.t("vault-health-unreachable", "Vault is unreachable");
    }
    if (banner) {
      if (state === "ok") {
        banner.hidden = true;
        banner.textContent = "";
      } else {
        banner.hidden = false;
        banner.textContent = (state === "sealed"
          ? Vault.t("vault-banner-sealed", "Vault is sealed. Metadata is readable, but reveal and rotate are disabled until an operator unseals it.")
          : Vault.t("vault-banner-unreachable", "Vault is unreachable. Metadata is readable, but secret actions return an error and never fall back to environment variables."));
      }
    }
  };

  Vault.filterValues = function () {
    function value(id) {
      var node = document.getElementById(id);
      return node ? String(node.value || "").trim() : "";
    }
    return {
      q: value("vault-search"),
      category: value("vault-category"),
      status: value("vault-status"),
      environment: value("vault-environment")
    };
  };

  Vault.renderList = function () {
    var body = document.getElementById("vault-list-body");
    var empty = document.getElementById("vault-empty");
    var loading = document.getElementById("vault-loading");
    if (!body) return;
    if (loading) loading.hidden = !Vault.state.loading;
    if (empty) empty.hidden = Vault.state.loading || !!Vault.state.loadError || Vault.state.items.length > 0;
    body.innerHTML = Vault.state.items.map(function (item) {
      var selected = item.id === Vault.state.selectedId ? " is-selected" : "";
      var owner = item.owner_username || String(item.owner_user_id || "").slice(0, 8);
      var references = Number(item.reference_count || 0);
      var referenceBadge = references > 0
        ? ' <span class="vault-muted" data-vault-references="' + Vault.esc(references) + '">' +
          Vault.esc(Vault.t("vault-reference-badge", "Used by { $count }", { count: references })) + "</span>"
        : "";
      return '<tr data-id="' + Vault.esc(item.id) + '" class="' + selected.trim() + '" tabindex="0">' +
        '<td><span class="vault-name">' + Vault.esc(item.name) + "</span>" +
        (item.secret_present ? "" : ' <span class="vault-muted">' + Vault.esc(Vault.t("vault-secret-missing", "metadata-only")) + "</span>") +
        referenceBadge +
        "</td>" +
        "<td>" + Vault.esc(Vault.categoryLabel(item.category)) + "</td>" +
        "<td>" + Vault.esc(Vault.environmentLabel(item.environment)) + "</td>" +
        "<td>" + Vault.esc(item.username || Vault.t("vault-none", "—")) + "</td>" +
        "<td>" + Vault.esc(owner) + "</td>" +
        '<td><span class="vault-status ' + Vault.esc(Vault.statusClass(item.status)) + '">' +
        Vault.esc(Vault.statusLabel(item.status)) + "</span></td>" +
        "<td>" + Vault.esc(item.expires_at ? Vault.formatDate(item.expires_at) : Vault.t("vault-none", "—")) + "</td>" +
        "<td>" + Vault.esc(item.last_rotated_at ? Vault.formatDate(item.last_rotated_at) : Vault.t("vault-none", "—")) + "</td>" +
        "<td>v" + Vault.esc(item.credential_version || 1) + "</td>" +
        "</tr>";
    }).join("");
  };

  function metaRow(label, value) {
    return "<div><dt>" + Vault.esc(label) + "</dt><dd>" + Vault.esc(value || Vault.t("vault-none", "—")) + "</dd></div>";
  }

  // A list refresh replaces every row. Resolve the new focus target by ID
  // only for explicit open/close actions, never for background refreshes.
  Vault.focusSelection = function (returnId) {
    var drawer = document.getElementById("vault-drawer");
    if (!drawer) return;
    var target;
    if (!drawer.hidden) {
      target = drawer.querySelector("h2");
      if (target) {
        target.tabIndex = -1;
        drawer.scrollTop = 0;
      }
    } else {
      var list = document.getElementById("vault-list-body");
      if (list) {
        target = Array.prototype.find.call(list.rows, function (row) {
          return row.getAttribute("data-id") === String(returnId);
        }) || list.closest(".vault-table-wrap");
      }
    }
    if (target) target.focus();
  };

  Vault.renderDrawer = function () {
    var drawer = document.getElementById("vault-drawer");
    var main = document.querySelector(".vault-main");
    if (!drawer) return;
    var item = Vault.state.items.filter(function (row) {
      return row.id === Vault.state.selectedId;
    })[0];
    if (!item) {
      drawer.hidden = true;
      drawer.replaceChildren();
      if (main) main.classList.remove("has-drawer");
      return;
    }
    drawer.hidden = false;
    if (main) main.classList.add("has-drawer");

    var tags = (item.tags || []).map(function (tag) {
      return '<span class="vault-tag">' + Vault.esc(tag) + "</span>";
    }).join(" ");
    // Notes, URL and arbitrary metadata are only for roles that may manage or
    // reveal this credential; a viewer must never see them rendered.
    var privileged = !!(item.can_manage || item.can_reveal);
    var metadata = item.metadata && typeof item.metadata === "object"
      ? JSON.stringify(item.metadata, null, 2)
      : "{}";
    var details = '<h3>' + Vault.esc(Vault.t("vault-details", "Metadata")) + "</h3>" +
      '<dl class="vault-meta">' +
      metaRow(Vault.t("vault-col-username", "Username"), item.username) +
      metaRow(Vault.t("vault-col-owner", "Owner"), item.owner_username || item.owner_user_id) +
      metaRow(Vault.t("vault-col-status", "Status"), Vault.statusLabel(item.status)) +
      metaRow(Vault.t("vault-col-expiry", "Expiry"), item.expires_at ? Vault.formatDate(item.expires_at) : "—") +
      metaRow(Vault.t("vault-col-rotation", "Last rotation"), item.last_rotated_at ? Vault.formatDate(item.last_rotated_at) : "—") +
      metaRow(Vault.t("vault-col-version", "Version"), "v" + (item.credential_version || 1)) +
      metaRow(Vault.t("vault-col-references", "Integration connections"), String(item.reference_count || 0)) +
      (privileged ? metaRow(Vault.t("vault-url", "URL"), item.url) : "") +
      "</dl>";
    if (Number(item.reference_count || 0) > 0) {
      details += '<p class="vault-muted" data-vault-references-hint>' +
        Vault.esc(Vault.t("vault-references-hint",
          "This credential is referenced by { $count } integration connection(s). Delete is refused while references exist; remove those connections first.",
          { count: item.reference_count })) + "</p>";
    }
    if (!privileged) {
      details += '<p class="vault-muted">' +
        Vault.esc(Vault.t("vault-restricted-fields",
          "Your role can see this credential's metadata only. Ask an owner for access to its notes and links.")) +
        "</p>";
    } else {
      details += (item.notes ? "<h3>" + Vault.esc(Vault.t("vault-notes", "Notes")) + "</h3><p>" + Vault.esc(item.notes) + "</p>" : "") +
        (tags ? "<h3>" + Vault.esc(Vault.t("vault-tags", "Tags")) + "</h3><p>" + tags + "</p>" : "") +
        "<h3>" + Vault.esc(Vault.t("vault-metadata", "Metadata fields")) + "</h3>" +
        "<pre class=\"vault-metadata\">" + Vault.esc(metadata) + "</pre>";
    }
    var html = "<h2>" + Vault.esc(item.name) + "</h2>" +
      '<p class="vault-muted">' + Vault.esc(Vault.categoryLabel(item.category)) + " · " +
      Vault.esc(Vault.environmentLabel(item.environment)) + "</p>" + details;

    var revealed = !!(Vault.state.revealed && Vault.state.revealed.itemId === item.id);
    if (item.secret_present && !revealed) {
      // #3524 — triage must never need the value. The inspector states that a
      // secret exists, without echoing any protected field.
      var maskedLabel = item.can_reveal || item.can_manage
        ? Vault.t("vault-triage-masked", "Secret is present. Values stay masked until you reveal them.")
        : Vault.t("vault-state-inaccessible", "Inaccessible");
      html += '<p class="vault-masked" data-vault-masked="true">' +
        '<span class="vault-masked-dots" aria-hidden="true">••••••••</span> ' +
        Vault.esc(maskedLabel) + "</p>";
    }

    if (revealed) {
      html += Vault.renderSecretBox(Vault.state.revealed);
    }

    html += '<div class="vault-drawer-actions">';
    if (item.can_reveal && item.secret_present) {
      html += '<button type="button" class="vault-btn vault-btn-primary" data-vault-action="reveal" data-id="' +
        Vault.esc(item.id) + '">' + Vault.esc(Vault.t("vault-reveal", "Reveal")) + "</button>";
    }
    html += '<button type="button" class="vault-btn" data-vault-action="audit" data-id="' +
      Vault.esc(item.id) + '">' + Vault.esc(Vault.t("vault-audit", "Audit trail")) + "</button>";
    if (item.can_manage) {
      html += '<button type="button" class="vault-btn" data-vault-action="edit" data-id="' + Vault.esc(item.id) + '">' +
        Vault.esc(Vault.t("vault-edit", "Edit")) + "</button>" +
        '<button type="button" class="vault-btn" data-vault-action="rotate" data-id="' + Vault.esc(item.id) + '">' +
        Vault.esc(Vault.t("vault-rotate", "Rotate")) + "</button>" +
        '<button type="button" class="vault-btn" data-vault-action="share" data-id="' + Vault.esc(item.id) + '">' +
        Vault.esc(Vault.t("vault-share", "Share")) + "</button>" +
        '<button type="button" class="vault-btn vault-btn-danger" data-vault-action="delete" data-id="' + Vault.esc(item.id) + '">' +
        Vault.esc(Vault.t("vault-delete", "Delete")) + "</button>";
    }
    html += '<button type="button" class="vault-btn" data-vault-action="close">' +
      Vault.esc(Vault.t("vault-close", "Close")) + "</button></div>";
    drawer.innerHTML = html;
  };

  Vault.renderSecretBox = function (revealed) {
    var values = revealed.fields || {};
    var keys = Object.keys(values);
    var rows = keys.map(function (key) {
      return '<div class="vault-secret-row"><label>' + Vault.esc(key) + "</label>" +
        '<code class="vault-secret-value" data-secret-key="' + Vault.esc(key) + '">' +
        Vault.esc(values[key]) + "</code>" +
        '<button type="button" class="vault-btn" data-copy-key="' + Vault.esc(key) + '">' +
        Vault.esc(Vault.t("vault-copy", "Copy")) + "</button></div>";
    }).join("");
    return '<div class="vault-secret-box" data-vault-revealed="true">' +
      '<div class="vault-secret-head"><h3>' + Vault.esc(Vault.t("vault-revealed-title", "Revealed values")) +
      " · v" + Vault.esc(revealed.version || 1) + "</h3>" +
      '<button type="button" class="vault-btn vault-btn-ghost" data-mask-now>' +
      Vault.esc(Vault.t("vault-mask-now", "Hide values now")) + "</button></div>" +
      (rows || "<p>" + Vault.esc(Vault.t("vault-no-secret", "No secret fields were stored for this item.")) + "</p>") +
      '<p class="vault-secret-hint">' + Vault.esc(Vault.t("vault-hide-hint", "These values hide automatically after 30 seconds.")) + "</p></div>";
  };

  function field(label, name, value, type) {
    return '<label class="vault-field"><span class="vault-label">' + Vault.esc(label) + "</span>" +
      '<input name="' + Vault.esc(name) + '" type="' + (type || "text") + '" value="' +
      Vault.esc(value || "") + '" autocomplete="off" /></label>';
  }

  function selectField(label, name, value) {
    var html = '<label class="vault-field"><span class="vault-label">' + Vault.esc(label) + "</span>" +
      '<select name="' + Vault.esc(name) + '">';
    var values = name === "category" ? CATEGORIES : name === "environment" ? ENVIRONMENTS : STATUSES;
    values.forEach(function (optionValue) {
      html += option(optionValue,
        name === "category" ? Vault.categoryLabel(optionValue)
          : name === "environment" ? Vault.environmentLabel(optionValue)
            : Vault.statusLabel(optionValue),
        optionValue === value);
    });
    return html + "</select></label>";
  }

  Vault.buildItemForm = function (item) {
    var editing = !!item;
    var category = item && item.category ? item.category : "app";
    var environment = item && item.environment ? item.environment : "prod";
    var metadata = item && item.metadata && typeof item.metadata === "object" ? item.metadata : {};
    var html = "<h2>" + Vault.esc(Vault.t(editing ? "vault-edit-title" : "vault-create-title",
      editing ? "Edit credential" : "New credential")) + "</h2>" +
      '<div class="vault-dialog-grid">' +
      field(Vault.t("vault-field-name", "Name"), "name", item && item.name ? item.name : "") +
      selectField(Vault.t("vault-filter-category", "Category"), "category", category) +
      selectField(Vault.t("vault-filter-environment", "Environment"), "environment", environment) +
      field(Vault.t("vault-field-username", "Username"), "username", item && item.username ? item.username : "") +
      field(Vault.t("vault-url", "URL"), "url", item && item.url ? item.url : "") +
      field(Vault.t("vault-col-expiry", "Expiry"), "expires_at",
        item && item.expires_at ? String(item.expires_at).slice(0, 10) : "", "date") +
      "</div>" +
      '<label class="vault-field"><span class="vault-label">' + Vault.esc(Vault.t("vault-notes", "Notes")) + "</span>" +
      '<textarea name="notes">' + Vault.esc(item && item.notes ? item.notes : "") + "</textarea></label>" +
      '<label class="vault-field"><span class="vault-label">' + Vault.esc(Vault.t("vault-tags", "Tags")) + "</span>" +
      '<input name="tags" type="text" autocomplete="off" value="' +
      Vault.esc(item && item.tags ? item.tags.join(", ") : "") + '" /></label>' +
      '<div class="vault-llm-fields"' + (category === "llm" ? "" : " hidden") + ">" +
      field(Vault.t("vault-llm-provider", "Provider"), "llm_provider", metadata.provider || "") +
      field(Vault.t("vault-llm-base-url", "Base URL"), "llm_base_url", metadata.base_url || "") +
      field(Vault.t("vault-llm-models", "Models (comma separated)"), "llm_models",
        Array.isArray(metadata.models) ? metadata.models.join(", ") : (metadata.models || "")) +
      field(Vault.t("vault-llm-default-model", "Default model"), "llm_default_model", metadata.default_model || "") +
      "</div>";

    if (editing) {
      html += '<p class="vault-muted">' + Vault.esc(Vault.t("vault-edit-secret-hint",
        "Secret values are not editable here. Use Rotate to write a new version.")) + "</p>";
      if (item.status) html += selectField(Vault.t("vault-col-status", "Status"), "status", item.status);
    } else {
      html += '<div class="vault-dialog-grid">' +
        field(Vault.t("vault-field-secret-username", "Secret username"), "secret_username", "") +
        field(Vault.t("vault-field-secret-password", "Password"), "secret_password", "", "password") +
        field(Vault.t("vault-field-secret-notes", "Secret notes"), "secret_notes", "") +
        field(Vault.t("vault-field-api-key", "API key"), "secret_api_key", "", "password") +
        "</div>";
    }
    html += '<p class="vault-dialog-error" data-vault-dialog-error></p>' +
      '<div class="vault-dialog-actions">' +
      '<button type="button" class="vault-btn" data-vault-dialog-cancel>' +
      Vault.esc(Vault.t("vault-cancel", "Cancel")) + "</button>" +
      '<button type="button" class="vault-btn vault-btn-primary" data-vault-dialog-submit>' +
      Vault.esc(Vault.t("vault-save", "Save")) + "</button></div>";
    return html;
  };

  Vault.buildShareForm = function (item) {
    return "<h2>" + Vault.esc(Vault.t("vault-share-title", "Share credential")) + "</h2>" +
      "<p>" + Vault.esc(item.name) + "</p>" +
      '<h3 class="vault-share-heading">' + Vault.esc(Vault.t("vault-shares-title", "People with access")) + "</h3>" +
      '<div class="vault-share-list" data-vault-shares><p class="vault-muted">' +
      Vault.esc(Vault.t("vault-shares-loading", "Loading shares…")) + "</p></div>" +
      field(Vault.t("vault-share-user", "User ID"), "share_user_id", "") +
      '<label class="vault-field"><span class="vault-label">' +
      Vault.esc(Vault.t("vault-share-role", "Role")) + "</span><select name=\"share_role\">" +
      option("viewer", Vault.t("vault-role-viewer", "Viewer"), true) +
      option("revealer", Vault.t("vault-role-revealer", "Revealer"), false) +
      "</select></label>" +
      '<p class="vault-dialog-error" data-vault-dialog-error></p>' +
      '<div class="vault-dialog-actions"><button type="button" class="vault-btn" data-vault-dialog-cancel>' +
      Vault.esc(Vault.t("vault-cancel", "Cancel")) + "</button>" +
      '<button type="button" class="vault-btn vault-btn-primary" data-vault-dialog-submit>' +
      Vault.esc(Vault.t("vault-save", "Save")) + "</button></div>";
  };

  Vault.buildRotateForm = function (item) {
    return "<h2>" + Vault.esc(Vault.t("vault-rotate-title", "Rotate secret")) + "</h2>" +
      "<p>" + Vault.esc(item.name) + " · v" + Vault.esc(item.credential_version || 1) + "</p>" +
      '<p class="vault-muted">' + Vault.esc(Vault.t("vault-rotate-hint",
        "A new Vault version is written and the item version increments. Old values are no longer served.")) + "</p>" +
      '<div class="vault-dialog-grid">' +
      field(Vault.t("vault-field-secret-username", "Secret username"), "secret_username", "") +
      field(Vault.t("vault-field-secret-password", "Password"), "secret_password", "", "password") +
      field(Vault.t("vault-field-secret-notes", "Secret notes"), "secret_notes", "") +
      field(Vault.t("vault-field-api-key", "API key"), "secret_api_key", "", "password") +
      field(Vault.t("vault-stepup-password", "Confirm your password to continue"), "stepup_password", "", "password") +
      "</div>" +
      '<p class="vault-dialog-error" data-vault-dialog-error></p>' +
      '<div class="vault-dialog-actions"><button type="button" class="vault-btn" data-vault-dialog-cancel>' +
      Vault.esc(Vault.t("vault-cancel", "Cancel")) + "</button>" +
      '<button type="button" class="vault-btn vault-btn-primary" data-vault-dialog-submit>' +
      Vault.esc(Vault.t("vault-rotate", "Rotate")) + "</button></div>";
  };

  Vault.buildImportForm = function () {
    return "<h2>" + Vault.esc(Vault.t("vault-import-title", "Import credential metadata")) + "</h2>" +
      '<p class="vault-muted">' + Vault.esc(Vault.t("vault-import-hint",
        "Paste a JSON array of metadata items or choose a .json file. Secrets are never imported.")) + "</p>" +
      '<label class="vault-field"><span class="vault-label">' +
      Vault.esc(Vault.t("vault-import-file", "JSON file")) + "</span>" +
      '<input type="file" accept=".json,application/json" name="import_file" class="vault-import-file" /></label>' +
      '<label class="vault-field"><span class="vault-label">' +
      Vault.esc(Vault.t("vault-import-json", "JSON metadata")) + "</span>" +
      '<textarea name="import_json" placeholder="[{\"name\":\"Example\",\"category\":\"llm\"}]"></textarea></label>' +
      '<p class="vault-dialog-error" data-vault-dialog-error></p>' +
      '<div class="vault-dialog-actions"><button type="button" class="vault-btn" data-vault-dialog-cancel>' +
      Vault.esc(Vault.t("vault-cancel", "Cancel")) + "</button>" +
      '<button type="button" class="vault-btn vault-btn-primary" data-vault-dialog-submit>' +
      Vault.esc(Vault.t("vault-import-apply", "Import")) + "</button></div>";
  };

  Vault.openDialog = function (html) {
    var dialog = document.getElementById("vault-dialog");
    var form = document.getElementById("vault-dialog-form");
    if (!dialog || !form) return;
    Vault.dialog.owner = Vault.sessionKey();
    Vault.dialog.node = dialog;
    form.innerHTML = html;
    if (typeof dialog.showModal === "function") dialog.showModal();
    else dialog.setAttribute("open", "open");
  };

  Vault.closeDialog = function () {
    Vault.state.passwordPrompt?.abort();
    Vault.dialog = { type: "", item: null };
    var dialog = document.getElementById("vault-dialog");
    var form = document.getElementById("vault-dialog-form");
    if (form) form.innerHTML = "";
    if (!dialog) return;
    if (typeof dialog.close === "function") dialog.close();
    else dialog.removeAttribute("open");
  };

  Vault.setDialogError = function (message) {
    var node = document.querySelector("[data-vault-dialog-error]");
    if (node) node.textContent = message || "";
  };
})(window);

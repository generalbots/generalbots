"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  var CATEGORIES = ["app", "infra", "finance", "hr", "legal", "marketing", "service",
    "channel", "device", "document", "partner", "portal", "llm", "other"];
  var STATUSES = ["active", "archived", "expired", "needs_review", "needs_secret_reentry"];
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
    Vault.state.healthy = state === "ok";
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
      limit: Vault.state.pageSize + 1,
      offset: Vault.state.offset,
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
    if (empty) empty.hidden = Vault.state.loading || Vault.state.failed || Vault.state.items.length > 0;
    var state = Vault.state;
    var first = state.offset + 1;
    document.getElementById("vault-range").textContent = !state.loading && !state.failed && state.items.length
      ? first + "–" + (state.offset + state.items.length) : "";
    document.getElementById("vault-previous").disabled = state.loading || !state.offset;
    document.getElementById("vault-next").disabled = state.loading || !state.hasNext;
    document.getElementById("vault-import-open").hidden = !state.canImport;
    var selectedStatus = document.getElementById("vault-status").value;
    document.querySelectorAll("[data-vault-filter]").forEach(function (node) {
      node.setAttribute("aria-pressed", String(node.dataset.vaultFilter === selectedStatus));
    });
    body.innerHTML = Vault.state.items.map(function (item) {
      var selected = item.id === Vault.state.selectedId ? " is-selected" : "";
      var owner = item.owner_username || String(item.owner_user_id || "").slice(0, 8);
      return '<tr data-id="' + Vault.esc(item.id) + '" class="' + selected.trim() + '" tabindex="0">' +
        '<td><span class="vault-name">' + Vault.esc(item.name) + "</span>" +
        (item.secret_present ? "" : ' <span class="vault-muted">' + Vault.esc(Vault.t("vault-secret-missing", "metadata-only")) + "</span>") +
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

  Vault.renderDrawer = function () {
    var drawer = document.getElementById("vault-drawer");
    var main = document.querySelector(".vault-main");
    if (!drawer) return;
    var item = Vault.state.items.filter(function (row) {
      return row.id === Vault.state.selectedId;
    })[0];
    if (!item) {
      drawer.replaceChildren();
      drawer.hidden = true;
      if (main) main.classList.remove("has-drawer");
      return;
    }
    drawer.hidden = false;
    if (main) main.classList.add("has-drawer");

    var privileged = !!(item.can_manage || item.can_reveal);
    var html = '<h2 id="vault-item-name">' + Vault.esc(item.name) + "</h2>" +
      '<p class="vault-muted">' + Vault.esc(Vault.categoryLabel(item.category)) + " · " +
      Vault.esc(Vault.environmentLabel(item.environment)) + "</p>" +
      '<h3>' + Vault.esc(Vault.t("vault-details", "Metadata")) + "</h3>" +
      '<dl class="vault-meta">' +
      metaRow(Vault.t("vault-col-username", "Username"), item.username) +
      metaRow(Vault.t("vault-col-owner", "Owner"), item.owner_username || item.owner_user_id) +
      metaRow(Vault.t("vault-col-status", "Status"), Vault.statusLabel(item.status)) +
      metaRow(Vault.t("vault-col-expiry", "Expiry"), item.expires_at ? Vault.formatDate(item.expires_at) : "—") +
      metaRow(Vault.t("vault-col-rotation", "Last rotation"), item.last_rotated_at ? Vault.formatDate(item.last_rotated_at) : "—") +
      metaRow(Vault.t("vault-col-version", "Version"), "v" + (item.credential_version || 1)) +
      (privileged ? metaRow(Vault.t("vault-url", "URL"), item.url) : "") +
      "</dl>";
    if (!privileged) {
      html += '<p class="vault-muted">' +
        Vault.esc(Vault.t("vault-restricted-fields",
          "Your role can see this credential's metadata only. Ask an owner for access to its notes and links.")) +
        "</p>";
    } else {
      var tags = (item.tags || []).map(function (tag) {
        return '<span class="vault-tag">' + Vault.esc(tag) + "</span>";
      }).join(" ");
      var metadata = item.metadata && typeof item.metadata === "object"
        ? JSON.stringify(item.metadata, null, 2) : "{}";
      html += (item.notes ? "<h3>" + Vault.esc(Vault.t("vault-notes", "Notes")) + "</h3><p>" + Vault.esc(item.notes) + "</p>" : "") +
        (tags ? "<h3>" + Vault.esc(Vault.t("vault-tags", "Tags")) + "</h3><p>" + tags + "</p>" : "") +
        (metadata !== "{}" ? "<details><summary>" + Vault.esc(Vault.t("vault-metadata", "Metadata fields")) +
          '</summary><pre class="vault-metadata">' + Vault.esc(metadata) + "</pre></details>" : "");
    }

    var revealed = item.can_reveal && item.secret_present && Vault.state.healthy &&
      Vault.state.revealed && Vault.state.revealed.itemId === item.id;
    if (revealed) html += Vault.renderSecretBox(Vault.state.revealed);

    html += '<div class="vault-drawer-actions">';
    if (revealed) {
      html += '<button type="button" class="vault-btn" data-vault-action="hide">' +
        Vault.esc(Vault.t("action-hide", "Hide")) + "</button>";
    } else if (item.can_reveal && item.secret_present && Vault.state.healthy) {
      html += '<button type="button" class="vault-btn vault-btn-primary" data-vault-action="reveal" data-id="' +
        Vault.esc(item.id) + '">' + Vault.esc(Vault.t("vault-reveal", "Reveal")) + "</button>";
    }
    if (item.can_manage) {
      html += '<button type="button" class="vault-btn" data-vault-action="edit" data-id="' + Vault.esc(item.id) + '">' +
        Vault.esc(Vault.t("vault-edit", "Edit")) + "</button>" +
        (Vault.state.healthy ? '<button type="button" class="vault-btn" data-vault-action="rotate" data-id="' + Vault.esc(item.id) + '">' +
        Vault.esc(item.secret_present ? Vault.t("vault-rotate", "Rotate") : Vault.t("vault-add-secret", "Add secret")) + "</button>" : "") +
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
      "<h3>" + Vault.esc(Vault.t("vault-revealed-title", "Revealed values")) + " · v" + Vault.esc(revealed.version || 1) + "</h3>" +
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
    if (value && !values.includes(value)) values = [value].concat(values);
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
    return "<h2>" + Vault.esc(item.secret_present ? Vault.t("vault-rotate-title", "Rotate secret") : Vault.t("vault-add-secret", "Add secret")) + "</h2>" +
      "<p>" + Vault.esc(item.name) + " · v" + Vault.esc(item.credential_version || 1) + "</p>" +
      '<p class="vault-muted">' + Vault.esc(Vault.t("vault-rotate-hint",
        "A new Vault version is written and the item version increments. Old values are no longer served.")) + "</p>" +
      '<div class="vault-dialog-grid">' +
      field(Vault.t("vault-field-secret-username", "Secret username"), "secret_username", "") +
      field(Vault.t("vault-field-secret-password", "Password"), "secret_password", "", "password") +
      field(Vault.t("vault-field-secret-notes", "Secret notes"), "secret_notes", "") +
      field(Vault.t("vault-field-api-key", "API key"), "secret_api_key", "", "password") +
      "</div>" +
      '<p class="vault-dialog-error" data-vault-dialog-error></p>' +
      '<div class="vault-dialog-actions"><button type="button" class="vault-btn" data-vault-dialog-cancel>' +
      Vault.esc(Vault.t("vault-cancel", "Cancel")) + "</button>" +
      '<button type="button" class="vault-btn vault-btn-primary" data-vault-dialog-submit>' +
      Vault.esc(item.secret_present ? Vault.t("vault-rotate", "Rotate") : Vault.t("vault-add-secret", "Add secret")) + "</button></div>";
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
      '<textarea name="import_json"></textarea></label>' +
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
    Vault.clearReveal();
    form.innerHTML = html;
    form.querySelectorAll("[data-vault-dialog-error]").forEach(function (node) { node.setAttribute("role", "alert"); });
    var name = form.querySelector('[name="name"]');
    if (name) { name.required = true; name.maxLength = 200; }
    form.querySelectorAll('[name^="secret_"]').forEach(function (node) {
      node.type = "password";
      node.autocomplete = "new-password";
      node.disabled = !Vault.state.healthy;
    });
    if (typeof dialog.showModal === "function") dialog.showModal();
    else dialog.setAttribute("open", "open");
  };

  Vault.closeDialog = function () {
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

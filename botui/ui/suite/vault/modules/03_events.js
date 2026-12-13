"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  Vault.dialog = { type: "", item: null };

  function formValue(name) {
    var node = document.querySelector('#vault-dialog-form [name="' + name + '"]');
    if (!node) return "";
    return name.startsWith("secret_") ? node.value : node.value.trim();
  }

  function toIsoDate(value) {
    if (!value) return undefined;
    var date = new Date(value + "T00:00:00Z");
    return isNaN(date.getTime()) ? undefined : date.toISOString();
  }

  function splitTags(value) {
    return String(value || "").split(",").map(function (tag) {
      return tag.trim();
    }).filter(Boolean);
  }

  Vault.refresh = async function (silent) {
    var state = Vault.state;
    var request = ++state.requestId;
    var failure = document.getElementById("vault-list-error");
    state.loading = true;
    state.failed = false;
    state.hasNext = false;
    state.items = [];
    if (!silent) state.selectedId = null;
    Vault.clearReveal();
    failure.hidden = true;
    Vault.renderList();
    try {
      var results = await Promise.all([
        Vault.loadHealth().catch(function () { return { state: "unreachable" }; }),
        Vault.loadItems(Vault.filterValues())
      ]);
      if (request !== state.requestId || !failure.isConnected) return;
      var page = results[1];
      if (!Array.isArray(page.items)) throw new Error("invalid_page");
      if (!page.items.length && state.offset) {
        state.offset = Math.max(0, state.offset - state.pageSize);
        return Vault.refresh();
      }
      Vault.renderHealth(results[0]);
      state.canImport = page.can_import === true;
      state.hasNext = page.items.length > state.pageSize;
      state.items = page.items.slice(0, state.pageSize);
      if (!currentItem(state.selectedId)) state.selectedId = null;
    } catch (error) {
      if (request !== state.requestId || !failure.isConnected) return;
      state.failed = true;
      state.canImport = state.healthy = false;
      state.selectedId = state.stepUp = null;
      failure.textContent = error && (error.status === 401 || error.status === 403)
        ? Vault.deniedMessage() : Vault.t("vault-error-load", "Could not load Vault items.");
      failure.hidden = false;
    } finally {
      if (request === state.requestId && failure.isConnected) {
        state.loading = false;
        Vault.renderList();
        Vault.renderDrawer();
        document.querySelector(".vault-table-wrap").scrollTop = 0;
      }
    }
  };

  Vault.selectItem = function (id) {
    if (Vault.state.selectedId !== id) {
      Vault.state.revealed = null;
      if (Vault.state.hideTimer) {
        clearTimeout(Vault.state.hideTimer);
        Vault.state.hideTimer = null;
      }
    }
    Vault.state.revealId++;
    Vault.state.selectedId = id;
    Vault.renderList();
    Vault.renderDrawer();
    var drawer = document.getElementById("vault-drawer");
    drawer.scrollTop = 0;
    drawer.focus();
  };

  function currentItem(id) {
    return Vault.state.items.filter(function (item) { return item.id === id; })[0];
  }

  Vault.openItemForm = function (item) {
    Vault.dialog = { type: "item", item: item || null };
    Vault.openDialog(Vault.buildItemForm(item || null));
  };

  Vault.openShare = function (item) {
    Vault.dialog = { type: "share", item: item };
    Vault.openDialog(Vault.buildShareForm(item));
  };

  Vault.openRotate = function (item) {
    Vault.dialog = { type: "rotate", item: item };
    Vault.openDialog(Vault.buildRotateForm(item));
  };

  Vault.openImport = function () {
    Vault.dialog = { type: "import", item: null };
    Vault.openDialog(Vault.buildImportForm());
  };

  Vault.deleteItem = function (item) {
    var message = Vault.t("vault-delete-confirm", "Delete this credential from Vault and the database?");
    function remove() {
      Vault.remove(item.id).then(function () {
        Vault.state.selectedId = null;
        Vault.state.revealed = null;
        Vault.notify(Vault.t("vault-toast-deleted", "Credential deleted."), "info");
        Vault.refresh(true);
      }).catch(function () {
        Vault.notify(Vault.t("vault-error-delete", "Could not delete this credential."), "error");
      });
    }
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      window.GBModal.confirm(message, Vault.t("vault-delete", "Delete"), remove, function () {});
      return;
    }
    if (window.confirm(message)) remove();
  };

  function buildMetadata() {
    var category = formValue("category");
    if (category !== "llm") return undefined;
    var models = formValue("llm_models");
    return {
      provider: formValue("llm_provider"),
      base_url: formValue("llm_base_url"),
      models: models ? models.split(",").map(function (model) { return model.trim(); }).filter(Boolean) : [],
      default_model: formValue("llm_default_model")
    };
  }

  function secretPayload() {
    var secret = {
      username: formValue("secret_username"),
      password: formValue("secret_password"),
      notes: formValue("secret_notes"),
      api_key: formValue("secret_api_key")
    };
    var has = Object.keys(secret).some(function (key) { return secret[key]; });
    return has ? secret : undefined;
  }

  Vault.submitItemForm = async function () {
    var editing = Vault.dialog.item;
    var payload = {
      name: formValue("name"),
      category: formValue("category") || "app",
      environment: formValue("environment") || "prod",
      username: formValue("username"),
      url: formValue("url"),
      notes: formValue("notes"),
      tags: splitTags(formValue("tags")),
      expires_at: toIsoDate(formValue("expires_at"))
    };
    var metadata = buildMetadata();
    if (metadata) payload.metadata = Object.assign({}, editing && editing.metadata, metadata);
    if (editing) {
      payload.clear_expiry = Boolean(editing.expires_at && !payload.expires_at);
      if (formValue("status") !== editing.status) payload.status = formValue("status");
      if (payload.category === editing.category) delete payload.category;
      await Vault.update(editing.id, payload);
      Vault.notify(Vault.t("vault-toast-updated", "Credential metadata updated."), "info");
    } else {
      var secret = secretPayload();
      if (secret) payload.secret = secret;
      await Vault.create(payload);
      Vault.notify(Vault.t("vault-toast-created", "Credential created."), "info");
    }
    Vault.closeDialog();
    await Vault.refresh(true);
  };

  Vault.submitShareForm = async function () {
    var userId = formValue("share_user_id");
    var role = formValue("share_role") || "viewer";
    if (!userId) {
      Vault.setDialogError(Vault.t("vault-share-user-required", "Enter the user ID to share with."));
      return;
    }
    await Vault.share(Vault.dialog.item.id, userId, role);
    Vault.notify(Vault.t("vault-toast-shared", "Credential shared."), "info");
    Vault.closeDialog();
    await Vault.refresh(true);
  };

  Vault.submitRotateForm = async function () {
    var secret = secretPayload();
    if (!secret) {
      Vault.setDialogError(Vault.t("vault-rotate-secret-required", "Enter at least one new secret value."));
      return;
    }
    var item = Vault.dialog.item;
    var token = await Vault.ensureStepUp();
    if (!item || item !== Vault.dialog.item || !item.can_manage || !Vault.state.healthy) return;
    await Vault.rotate(item.id, token, secret);
    Vault.state.revealed = null;
    Vault.notify(Vault.t("vault-toast-rotated", "Secret rotated. The version was incremented."), "info");
    Vault.closeDialog();
    await Vault.refresh(true);
  };

  function readImportText() {
    var text = formValue("import_json");
    var fileInput = document.querySelector('#vault-dialog-form [name="import_file"]');
    var file = fileInput && fileInput.files && fileInput.files[0];
    if (file && !text) {
      return file.text();
    }
    return Promise.resolve(text);
  }

  Vault.submitImportForm = async function () {
    var text = await readImportText();
    if (!text) {
      Vault.setDialogError(Vault.t("vault-import-empty", "Paste JSON or choose a file."));
      return;
    }
    var parsed;
    try {
      parsed = JSON.parse(text);
    } catch (error) {
      Vault.setDialogError(Vault.t("vault-import-invalid", "The JSON could not be parsed."));
      return;
    }
    var items = Array.isArray(parsed) ? parsed : parsed && Array.isArray(parsed.items) ? parsed.items : null;
    if (!items) {
      Vault.setDialogError(Vault.t("vault-import-shape", "Expected a JSON array of metadata items."));
      return;
    }
    var result = await Vault.importItems(items);
    Vault.closeDialog();
    Vault.notify(Vault.t("vault-import-result",
      "Imported: {inserted} new, {updated} updated, {skipped} skipped.",
      { inserted: result.inserted, updated: result.updated, skipped: result.skipped }), "info");
    await Vault.refresh(true);
  };

  function onDialogSubmit() {
    var form = document.getElementById("vault-dialog-form");
    var submit = form.querySelector("[data-vault-dialog-submit]");
    if (!submit || submit.disabled || !form.reportValidity()) return;
    submit.disabled = true;
    var cancel = form.querySelector("[data-vault-dialog-cancel]");
    cancel.disabled = true;
    var handler = Vault.dialog.type === "share" ? Vault.submitShareForm
      : Vault.dialog.type === "rotate" ? Vault.submitRotateForm
        : Vault.dialog.type === "import" ? Vault.submitImportForm
          : Vault.submitItemForm;
    Promise.resolve(handler()).catch(function (error) {
      if (error && error.code === "step_up_cancelled") return;
      if (error && (error.status === 401 || error.status === 403)) {
        Vault.state.stepUp = null;
        if (error.code !== "step_up_failed" && error.code !== "step_up_required") {
          Vault.setDialogError(Vault.deniedMessage());
          return;
        }
      }
      Vault.setDialogError(Vault.t("vault-error-save", "Could not save this change."));
    }).finally(function () { cancel.disabled = submit.disabled = false; });
  }

  Vault.bind = function () {
    var newButton = document.getElementById("vault-new");
    if (newButton) newButton.addEventListener("click", function () { Vault.openItemForm(null); });
    var refreshButton = document.getElementById("vault-refresh");
    if (refreshButton) refreshButton.addEventListener("click", function () { Vault.refresh(); });
    var importButton = document.getElementById("vault-import-open");
    if (importButton) importButton.addEventListener("click", Vault.openImport);

    var searchTimer;
    function restart() {
      clearTimeout(searchTimer);
      Vault.state.offset = 0;
      Vault.refresh();
    }
    document.querySelectorAll("[data-vault-filter]").forEach(function (button) {
      button.onclick = function () {
        document.getElementById("vault-status").value = button.dataset.vaultFilter;
        restart();
      };
    });
    document.getElementById("vault-previous").onclick = function () {
      Vault.state.offset = Math.max(0, Vault.state.offset - Vault.state.pageSize);
      Vault.refresh();
    };
    document.getElementById("vault-next").onclick = function () {
      Vault.state.offset += Vault.state.pageSize;
      Vault.refresh();
    };
    ["vault-search", "vault-category", "vault-status", "vault-environment"].forEach(function (id) {
      var node = document.getElementById(id);
      if (node) node.addEventListener(id === "vault-search" ? "input" : "change", function () {
        if (id !== "vault-search") return restart();
        clearTimeout(searchTimer);
        searchTimer = setTimeout(restart, 250);
      });
    });

    var categorySelect = document.getElementById("vault-dialog-form");
    if (categorySelect) {
      categorySelect.onsubmit = function (event) { event.preventDefault(); onDialogSubmit(); };
      var dialog = document.getElementById("vault-dialog");
      dialog.oncancel = function (event) {
        if (categorySelect.querySelector("[data-vault-dialog-submit]:disabled")) event.preventDefault();
      };
      dialog.onclose = function () {
        if (dialog.open) return;
        categorySelect.replaceChildren();
        Vault.dialog = { type: "", item: null };
      };
      categorySelect.addEventListener("change", function (event) {
        if (event.target && event.target.name === "category") {
          var llm = document.querySelector(".vault-llm-fields");
          if (llm) llm.hidden = event.target.value !== "llm";
        }
      });
      categorySelect.addEventListener("click", function (event) {
        var submit = event.target.closest ? event.target.closest("[data-vault-dialog-submit]") : null;
        if (submit) { onDialogSubmit(); return; }
        var cancel = event.target.closest ? event.target.closest("[data-vault-dialog-cancel]") : null;
        if (cancel) Vault.closeDialog();
      });
    }

    var list = document.getElementById("vault-list-body");
    if (list) {
      list.addEventListener("click", function (event) {
        var row = event.target.closest ? event.target.closest("tr[data-id]") : null;
        if (row) Vault.selectItem(row.getAttribute("data-id"));
      });
      list.addEventListener("keydown", function (event) {
        if (event.key !== "Enter" && event.key !== " ") return;
        var row = event.target.closest ? event.target.closest("tr[data-id]") : null;
        if (row) {
          event.preventDefault();
          Vault.selectItem(row.getAttribute("data-id"));
        }
      });
    }

    var drawer = document.getElementById("vault-drawer");
    if (drawer) {
      drawer.addEventListener("click", function (event) {
        var copy = event.target.closest ? event.target.closest("[data-copy-key]") : null;
        if (copy) {
          var value = copy.closest(".vault-secret-row").querySelector(".vault-secret-value");
          if (value && navigator.clipboard) {
            navigator.clipboard.writeText(value.textContent || "").then(function () {
              Vault.notify(Vault.t("vault-copied", "Copied to the clipboard."), "info");
            }).catch(function () { value.focus(); });
          }
          return;
        }
        var action = event.target.closest ? event.target.closest("[data-vault-action]") : null;
        if (!action) return;
        var id = action.getAttribute("data-id");
        var item = currentItem(id);
        var kind = action.getAttribute("data-vault-action");
        if (kind === "hide") {
          Vault.clearReveal();
        } else if (kind === "close") {
          var returnId = Vault.state.selectedId;
          Vault.state.selectedId = null;
          Vault.clearReveal();
          Vault.renderList();
          var row = list.querySelector('tr[data-id="' + CSS.escape(returnId) + '"]');
          if (row) row.focus();
        } else if (kind === "reveal" && item) {
          Vault.revealItem(item);
        } else if (kind === "edit" && item) {
          Vault.openItemForm(item);
        } else if (kind === "rotate" && item) {
          Vault.openRotate(item);
        } else if (kind === "share" && item) {
          Vault.openShare(item);
        } else if (kind === "delete" && item) {
          Vault.deleteItem(item);
        }
      });
    }

    // Clear secrets and invalidate pending reveals when Vault loses visibility.
    if (Vault.events) Vault.events.abort();
    Vault.events = new AbortController();
    var signal = Vault.events.signal;
    function maskSensitive() {
      Vault.state.stepUp = null;
      Vault.clearReveal();
    }
    document.addEventListener("gb-window-close", function (event) {
      var id = event.detail && event.detail.id;
      if (id === "vault" || (id && id.indexOf("vault-") === 0)) {
        maskSensitive();
        Vault.events.abort();
      }
    }, { signal: signal });
    document.addEventListener("visibilitychange", function () {
      if (document.hidden) maskSensitive();
    }, { signal: signal });
    window.addEventListener("pagehide", maskSensitive, { signal: signal });
    var appRoot = document.querySelector('.gb-app[data-gb-app="vault"]');
    var host = appRoot && (appRoot.closest('[id^="window-vault"]') || appRoot);
    if (host && typeof MutationObserver === "function") {
      var observer = new MutationObserver(function () {
        if (host.hidden || host.style.display === "none") maskSensitive();
      });
      observer.observe(host, { attributes: true, attributeFilter: ["hidden", "style"] });
      signal.addEventListener("abort", function () { observer.disconnect(); }, { once: true });
    }
  };
})(window);

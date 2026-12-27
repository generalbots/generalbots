"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  Vault.dialog = { type: "", item: null };

  Vault.refresh = async function (silent) {
    // #3524 — a reload can change permissions or the credential version, so
    // any value on screen is masked before the new metadata arrives.
    Vault.clearReveal();
    var state = Vault.state;
    var request = state.refreshRequest = {};
    function current() { return state === Vault.state && state.refreshRequest === request; }
    Vault.state.loading = true;
    if (!silent) Vault.renderList();
    if (state.locked) { state.loading = false; return false; }
    try {
      var results = await Promise.all([
        Vault.loadHealth().catch(function (error) { return { state: "unreachable", message: error.message }; }),
        Vault.loadItems(Vault.filterValues())
      ]);
      if (!current()) return false;
      Vault.renderHealth(results[0]);
      Vault.state.items = Array.isArray(results[1].items) ? results[1].items : [];
      Vault.state.loadError = null;
      if (Vault.state.selectedId && !Vault.state.items.some(function (item) {
        return item.id === Vault.state.selectedId;
      })) {
        Vault.state.selectedId = null;
        Vault.state.revealed = null;
      }
      return true;
    } catch (error) {
      if (!current()) return false;
      Vault.state.items = [];
      Vault.state.selectedId = null;
      Vault.state.loadError = error && (error.status === 403 || error.status === 401) &&
        !error.code
        ? Vault.t("vault-error-denied",
          "You do not have access to Vault. Ask an administrator for the Vault role.")
        : Vault.errorMessage(error, "vault-error-load", "Could not load Vault items.");
      Vault.notify(Vault.state.loadError, "error");
      return false;
    } finally {
      if (current()) {
        Vault.state.loading = false;
        Vault.renderList();
        Vault.renderDrawer();
      }
    }
  };

  Vault.selectItem = function (id) {
    if (Vault.state.selectedId !== id) {
      Vault.clearReveal();
    }
    Vault.state.selectedId = id;
    Vault.renderList();
    Vault.renderDrawer();
    Vault.focusSelection(id);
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
    if (typeof Vault.refreshShares === "function") Vault.refreshShares(item);
  };

  Vault.openRotate = function (item) {
    Vault.dialog = { type: "rotate", item: item };
    Vault.openDialog(Vault.buildRotateForm(item));
  };

  Vault.openImport = function () {
    Vault.dialog = { type: "import", item: null };
    Vault.openDialog(Vault.buildImportForm());
  };

  Vault.revealItem = async function (item) {
    if (!item || !item.can_reveal) {
      Vault.notify(Vault.t("vault-error-denied",
        "You do not have access to Vault. Ask an administrator for the Vault role."), "error");
      return;
    }
    if (!item.secret_present) {
      Vault.notify(Vault.t("vault-error-secret-missing",
        "This credential has no stored secret yet. Use Rotate or re-enter to store a value."), "error");
      return;
    }
    if (Vault.state.loading) return;
    var state = Vault.state;
    var generation = ++state.revealGeneration;
    var owner = Vault.sessionKey();
    function current() {
      if (state !== Vault.state || generation !== (Vault.state.revealGeneration || 0)) return false;
      return owner === Vault.sessionKey() && state.selectedId === item.id && !document.hidden;
    }
    try {
      var token = await Vault.ensureStepUp(current);
      if (!current()) return;
      var result = await Vault.reveal(item.id, token);
      if (!current()) return;
      Vault.state.revealed = {
        itemId: item.id,
        fields: result.fields || {},
        version: result.version || item.credential_version || 1
      };
      Vault.renderDrawer();
      if (Vault.state.hideTimer) clearTimeout(Vault.state.hideTimer);
      Vault.state.hideTimer = setTimeout(function () {
        Vault.clearReveal();
        Vault.notify(Vault.t("vault-reveal-hidden", "Revealed values were hidden."), "info");
      }, 30000);
      Vault.notify(Vault.t("vault-toast-revealed", "Secret revealed. It hides in 30 seconds."), "info");
    } catch (error) {
      if (error && (error.name === "AbortError" || error.code === "step_up_cancelled")) return;
      if (!current()) return;
      if (error && error.code === "step_up_failed") Vault.state.stepUp = null;
      Vault.notify(Vault.errorMessage(error, "vault-error-reveal",
        "Could not reveal this credential."), "error");
    }
  };

  Vault.deleteItem = function (item) {
    var owner = Vault.sessionKey(), state = Vault.state;
    function valid() {
      return state === Vault.state && owner === Vault.sessionKey() && currentItem(item.id) === item;
    }
    var references = Number(item.reference_count || 0);
    var message = references > 0
      ? Vault.t("vault-delete-confirm-in-use",
        "This credential is referenced by { $count } integration connection(s). Delete is refused while references exist.",
        { count: references })
      : Vault.t("vault-delete-confirm", "Delete this credential from Vault and the database?");
    function remove() {
      if (!valid() || document.hidden || state.selectedId !== item.id) return;
      Vault.remove(item.id).then(function () {
        if (!valid()) return;
        if (state.selectedId !== item.id) return Vault.refresh(true);
        Vault.state.selectedId = null;
        Vault.state.revealed = null;
        Vault.notify(Vault.t("vault-toast-deleted", "Credential deleted."), "info");
        Vault.refresh(true);
      }).catch(function (error) {
        if (valid()) Vault.notify(Vault.errorMessage(error, "vault-error-delete",
          "Could not delete this credential."), "error");
      });
    }
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      window.GBModal.confirm(message, Vault.t("vault-delete", "Delete"), remove, function () {});
      return;
    }
    window.gbLogError ? window.gbLogError(new Error("GBModal unavailable"), "vault:delete") : null;
  };

  Vault.bind = function () {
    var newButton = document.getElementById("vault-new");
    if (newButton) newButton.addEventListener("click", function () { Vault.openItemForm(null); });
    var refreshButton = document.getElementById("vault-refresh");
    if (refreshButton) refreshButton.addEventListener("click", function () { Vault.refresh(); });
    var importButton = document.getElementById("vault-import-open");
    if (importButton) importButton.addEventListener("click", Vault.openImport);

    ["vault-search", "vault-category", "vault-status", "vault-environment"].forEach(function (id) {
      var node = document.getElementById(id);
      if (node) node.addEventListener(id === "vault-search" ? "input" : "change", function () {
        Vault.refresh();
      });
    });

    var dialogNode = document.getElementById("vault-dialog");
    dialogNode?.addEventListener("close", function () {
      if (!dialogNode.open && Vault.dialog.node === dialogNode) Vault.closeDialog();
    });
    var categorySelect = document.getElementById("vault-dialog-form");
    if (categorySelect) {
      categorySelect.addEventListener("change", function (event) {
        if (event.target && event.target.name === "category") {
          var llm = document.querySelector(".vault-llm-fields");
          if (llm) llm.hidden = event.target.value !== "llm";
        }
      });
      categorySelect.addEventListener("click", function (event) {
        var submit = event.target.closest ? event.target.closest("[data-vault-dialog-submit]") : null;
        if (submit) { if (typeof Vault.onDialogSubmit === "function") Vault.onDialogSubmit(); return; }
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
        var maskNow = event.target.closest ? event.target.closest("[data-mask-now]") : null;
        if (maskNow) {
          Vault.clearReveal();
          Vault.notify(Vault.t("vault-reveal-hidden", "Revealed values were hidden."), "info");
          return;
        }
        var copy = event.target.closest ? event.target.closest("[data-copy-key]") : null;
        if (copy) {
          var key = copy.getAttribute("data-copy-key");
          var value = drawer.querySelector('[data-secret-key="' + key.replace(/"/g, '\\"') + '"]');
          if (value && navigator.clipboard) {
            navigator.clipboard.writeText(value.textContent || "").then(function () {
              Vault.notify(Vault.t("vault-copied", "Copied to the clipboard."), "info");
            });
          }
          return;
        }
        var action = event.target.closest ? event.target.closest("[data-vault-action]") : null;
        if (!action) return;
        var id = action.getAttribute("data-id");
        var item = currentItem(id);
        var kind = action.getAttribute("data-vault-action");
        if (kind === "close") {
          var returnId = Vault.state.selectedId;
          Vault.state.selectedId = null;
          Vault.clearReveal();
          Vault.renderList();
          Vault.renderDrawer();
          Vault.focusSelection(returnId);
        } else if (kind === "reveal" && item) {
          Vault.revealItem(item);
        } else if (kind === "audit" && item) {
          if (typeof Vault.openAudit === "function") Vault.openAudit(item);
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

    // Clear revealed secrets and any in-flight reveal when the app window is
    // minimized or closed, or when the tab is hidden, so synthetic values do
    // not survive outside the drawer.
    var appRoot = document.querySelector('.gb-app[data-gb-app="vault"]');
    function maskSensitive() {
      if (!appRoot?.isConnected) return;
      if (Vault.dialog.node?.open) Vault.closeDialog();
      Vault.state.stepUp = null;
      Vault.state.passwordPrompt?.abort();
      if (Vault.state.selectedId || Vault.state.revealed || Vault.state.hideTimer) {
        Vault.clearReveal();
      }
    }
    document.addEventListener("gb-window-close", function (event) {
      var id = event && event.detail && event.detail.id;
      if (id && (id === "vault" || id.indexOf("vault-") === 0)) maskSensitive();
    });
    document.addEventListener("visibilitychange", function () {
      if (document.hidden) maskSensitive();
    });
    window.addEventListener("pagehide", maskSensitive);
    var host = document.getElementById("window-vault") || appRoot;
    if (host && typeof MutationObserver === "function") {
      new MutationObserver(function () {
        if (host.hidden || host.style.display === "none") maskSensitive();
      }).observe(host, { attributes: true, attributeFilter: ["hidden", "style"] });
    }
    if (typeof Vault.bindActivity === "function") Vault.bindActivity();
  };
})(window);

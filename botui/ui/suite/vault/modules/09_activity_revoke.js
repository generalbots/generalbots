"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  function esc(value) {
    return Vault.esc ? Vault.esc(value) : String(value == null ? "" : value);
  }

  function roleLabel(role) {
    return Vault.t("vault-role-" + role, role);
  }

  function actionLabel(action) {
    var key = String(action || "").replace(/_/g, "-");
    return Vault.t("vault-event-" + key, action);
  }

  function formatWhen(value) {
    if (!value) return Vault.t("vault-none", "—");
    var date = new Date(value);
    if (isNaN(date.getTime())) return esc(value);
    try {
      return new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(date);
    } catch (ignore) {
      return date.toISOString().replace("T", " ").slice(0, 16);
    }
  }

  function renderShares(shares) {
    if (!shares || !shares.length) {
      return '<p class="vault-muted">' + esc(Vault.t("vault-shares-empty",
        "Not shared with anyone yet.")) + "</p>";
    }
    return '<ul class="vault-share-list-items">' + shares.map(function (share) {
      var name = share.username || share.email || String(share.user_id || "").slice(0, 8);
      var detail = share.email && share.email !== name ? " · " + share.email : "";
      return '<li class="vault-share-item" data-vault-share-user="' + esc(share.user_id) + '">' +
        '<span class="vault-share-who">' + esc(name) + esc(detail) + "</span>" +
        '<span class="vault-share-role">' + esc(roleLabel(share.role)) + "</span>" +
        '<button type="button" class="vault-btn vault-btn-danger" data-vault-revoke-share="' +
        esc(share.user_id) + '">' + esc(Vault.t("vault-share-revoke", "Revoke")) + "</button></li>";
    }).join("") + "</ul>";
  }

  Vault.refreshShares = async function (item) {
    var dialog = Vault.dialog;
    if (!dialog || dialog.type !== "share" || !dialog.item || dialog.item.id !== item.id) return;
    var request = (dialog.shareRequest || 0) + 1;
    dialog.shareRequest = request;
    function current() {
      return Vault.dialog === dialog && dialog.item && dialog.item.id === item.id &&
        dialog.shareRequest === request;
    }
    var target = document.querySelector("#vault-dialog-form [data-vault-shares]");
    if (target) {
      target.innerHTML = '<p class="vault-muted">' + esc(Vault.t("vault-shares-loading",
        "Loading shares…")) + "</p>";
    }
    try {
      var result = await Vault.loadShares(item.id);
      if (!current()) return;
      var node = document.querySelector("#vault-dialog-form [data-vault-shares]");
      if (node) node.innerHTML = renderShares(Array.isArray(result.shares) ? result.shares : []);
    } catch (error) {
      if (!current()) return;
      var box = document.querySelector("#vault-dialog-form [data-vault-shares]");
      if (box) box.innerHTML = '<p class="vault-dialog-error">' +
        esc(Vault.errorMessage(error, "vault-shares-error", "Could not load shares.")) + "</p>";
    }
  };

  Vault.confirmRevokeShare = function (userId) {
    var dialog = Vault.dialog;
    if (!dialog || dialog.type !== "share" || !dialog.item || !userId) return;
    var item = dialog.item;
    function run() {
      Vault.revokeShare(item.id, userId).then(function () {
        if (Vault.dialog !== dialog) return;
        Vault.notify(Vault.t("vault-share-revoked", "Access revoked."), "info");
        Vault.refreshShares(item);
        Vault.refresh(true);
      }).catch(function (error) {
        Vault.notify(Vault.errorMessage(error, "vault-share-revoke-failed",
          "Could not revoke access."), "error");
      });
    }
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      window.GBModal.confirm(
        Vault.t("vault-share-revoke-confirm", "Revoke this person's access to the credential?"),
        Vault.t("vault-share-revoke", "Revoke"), run, function () {});
      return;
    }
    run();
  };

  function renderEvents(events) {
    if (!events || !events.length) {
      return '<p class="vault-muted">' + esc(Vault.t("vault-event-empty", "No audit events yet.")) + "</p>";
    }
    return '<ol class="vault-event-items">' + events.map(function (event) {
      var actor = event.actor_username || event.actor_email ||
        (event.actor_user_id ? String(event.actor_user_id).slice(0, 8) : Vault.t("vault-event-system", "System"));
      var resultLabel = event.allowed === false
        ? Vault.t("vault-event-denied", "Denied")
        : Vault.t("vault-event-allowed", "Allowed");
      var itemLabel = event.item_name ? '<span class="vault-event-item">' + esc(event.item_name) + "</span>" : "";
      var version = event.metadata && event.metadata.version
        ? " · v" + event.metadata.version : "";
      var reason = event.reason ? " · " + event.reason : "";
      return '<li class="vault-event-row" data-vault-event-action="' + esc(event.action) +
        '" data-allowed="' + (event.allowed === false ? "false" : "true") + '">' +
        '<div class="vault-event-head"><strong>' + esc(actionLabel(event.action)) + "</strong>" +
        itemLabel + '<span class="vault-event-result">' + esc(resultLabel) + "</span></div>" +
        '<div class="vault-event-meta">' + esc(formatWhen(event.created_at)) + " · " +
        esc(actor) + esc(version) + esc(reason) + "</div></li>";
    }).join("") + "</ol>";
  }

  function auditForm(title, subtitle) {
    return "<h2>" + esc(title) + "</h2>" +
      (subtitle ? '<p class="vault-muted">' + esc(subtitle) + "</p>" : "") +
      '<div class="vault-event-list" data-vault-audit-list><p class="vault-muted">' +
      esc(Vault.t("vault-event-loading", "Loading audit history…")) + "</p></div>" +
      '<p class="vault-dialog-error" data-vault-dialog-error></p>' +
      '<div class="vault-dialog-actions">' +
      '<button type="button" class="vault-btn" data-vault-audit-refresh>' +
      esc(Vault.t("vault-event-refresh", "Refresh")) + "</button>" +
      '<button type="button" class="vault-btn vault-btn-primary" data-vault-dialog-cancel>' +
      esc(Vault.t("vault-close", "Close")) + "</button></div>";
  }

  function paintEvents(dialog, list, error) {
    if (Vault.dialog !== dialog) return;
    var node = document.querySelector("#vault-dialog-form [data-vault-audit-list]");
    if (!node) return;
    if (error) {
      node.innerHTML = '<p class="vault-dialog-error">' +
        esc(Vault.errorMessage(error, "vault-event-error", "Could not load the audit history.")) + "</p>";
      return;
    }
    node.innerHTML = renderEvents(list);
  }

  Vault.openAudit = async function (item) {
    if (!item) return;
    var dialog = { type: "audit", item: item };
    Vault.dialog = dialog;
    Vault.openDialog(auditForm(Vault.t("vault-event-title", "Audit history"), item.name));
    try {
      var result = await Vault.loadItemEvents(item.id);
      paintEvents(dialog, Array.isArray(result.events) ? result.events : null, null);
    } catch (error) {
      paintEvents(dialog, null, error);
    }
  };

  Vault.openEvents = async function () {
    var dialog = { type: "events", item: null };
    Vault.dialog = dialog;
    Vault.openDialog(auditForm(Vault.t("vault-events", "Audit log"),
      Vault.t("vault-event-list-hint", "Recent Vault activity for your account and tenant.")));
    try {
      var result = await Vault.loadEvents();
      paintEvents(dialog, Array.isArray(result.events) ? result.events : null, null);
    } catch (error) {
      paintEvents(dialog, null, error);
    }
  };

  async function reloadAuditDialog() {
    var dialog = Vault.dialog;
    if (!dialog) return;
    var node = document.querySelector("#vault-dialog-form [data-vault-audit-list]");
    if (node) {
      node.innerHTML = '<p class="vault-muted">' + esc(Vault.t("vault-event-loading",
        "Loading audit history…")) + "</p>";
    }
    try {
      if (dialog.type === "audit" && dialog.item) {
        var itemResult = await Vault.loadItemEvents(dialog.item.id);
        paintEvents(dialog, Array.isArray(itemResult.events) ? itemResult.events : null, null);
      } else if (dialog.type === "events") {
        var orgResult = await Vault.loadEvents();
        paintEvents(dialog, Array.isArray(orgResult.events) ? orgResult.events : null, null);
      } else if (dialog.type === "share" && dialog.item) {
        Vault.refreshShares(dialog.item);
      }
    } catch (error) {
      paintEvents(dialog, null, error);
    }
  }

  Vault.bindActivity = function () {
    var eventsButton = document.getElementById("vault-events-open");
    if (eventsButton && !eventsButton.getAttribute("data-vault-bound")) {
      eventsButton.setAttribute("data-vault-bound", "true");
      eventsButton.addEventListener("click", function () { Vault.openEvents(); });
    }
    var form = document.getElementById("vault-dialog-form");
    if (!form || form.getAttribute("data-vault-activity-bound")) return;
    form.setAttribute("data-vault-activity-bound", "true");
    form.addEventListener("click", function (event) {
      var revoke = event.target.closest ? event.target.closest("[data-vault-revoke-share]") : null;
      if (revoke) {
        event.preventDefault();
        Vault.confirmRevokeShare(revoke.getAttribute("data-vault-revoke-share"));
        return;
      }
      var refresh = event.target.closest ? event.target.closest("[data-vault-audit-refresh]") : null;
      if (refresh) {
        event.preventDefault();
        reloadAuditDialog();
      }
    });
  };
})(window);

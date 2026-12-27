"use strict";

(function (window) {
  var Vault = window.Vault;
  if (!Vault) return;

  function formValue(name) {
    var node = document.querySelector('#vault-dialog-form [name="' + name + '"]');
    return node ? String(node.value || "").trim() : "";
  }

  function rawValue(name) {
    var node = document.querySelector('#vault-dialog-form [name="' + name + '"]');
    return node ? String(node.value || "") : "";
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
      password: rawValue("secret_password"),
      notes: formValue("secret_notes"),
      api_key: formValue("secret_api_key")
    };
    var has = Object.keys(secret).some(function (key) { return secret[key]; });
    return has ? secret : undefined;
  }

  function active(dialog) {
    return dialog === Vault.dialog && dialog.owner === Vault.sessionKey() && dialog.node?.open &&
      dialog.node.isConnected && !document.hidden;
  }

  Vault.submitStepUpDialog = function (dialog) {
    var password = rawValue("stepup_password");
    if (!password) {
      Vault.setDialogError(Vault.t("vault-stepup-password-required",
        "Enter your password to confirm."));
      return;
    }
    var finish = dialog.resolve;
    dialog.resolve = null;
    if (typeof finish === "function") finish(password);
  };

  Vault.submitItemForm = async function (dialog) {
    var editing = dialog.item;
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
    if (metadata) payload.metadata = metadata;
    if (editing) {
      payload.status = formValue("status") || editing.status || "active";
      await Vault.update(editing.id, payload);
      if (!active(dialog)) return;
      Vault.notify(Vault.t("vault-toast-updated", "Credential metadata updated."), "info");
    } else {
      var secret = secretPayload();
      if (secret) payload.secret = secret;
      await Vault.create(payload);
      if (!active(dialog)) return;
      Vault.notify(Vault.t("vault-toast-created", "Credential created."), "info");
    }
    Vault.closeDialog();
    await Vault.refresh(true);
  };

  Vault.submitShareForm = async function (dialog) {
    var userId = formValue("share_user_id");
    var role = formValue("share_role") || "viewer";
    if (!userId) {
      Vault.setDialogError(Vault.t("vault-share-user-required", "Enter the user ID to share with."));
      return;
    }
    await Vault.share(dialog.item.id, userId, role);
    if (!active(dialog)) return;
    Vault.notify(Vault.t("vault-toast-shared", "Credential shared."), "info");
    Vault.closeDialog();
    await Vault.refresh(true);
  };

  Vault.submitRotateForm = async function (dialog) {
    var secret = secretPayload();
    if (!secret) {
      Vault.setDialogError(Vault.t("vault-rotate-secret-required",
        "Enter at least one new secret value."));
      return;
    }
    var id = dialog.item.id;
    var token = await Vault.ensureStepUp(function () { return active(dialog); });
    if (!active(dialog) || !token) return;
    await Vault.rotate(id, token, secret);
    if (!active(dialog)) return;
    Vault.clearReveal();
    Vault.notify(Vault.t("vault-toast-rotated",
      "Secret rotated. The version was incremented."), "info");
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

  Vault.submitImportForm = async function (dialog) {
    var text = await readImportText();
    if (!active(dialog)) return;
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
    if (!active(dialog)) return;
    Vault.closeDialog();
    Vault.notify(Vault.t("vault-import-result",
      "Imported: {inserted} new, {updated} updated, {skipped} skipped.",
      { inserted: result.inserted, updated: result.updated, skipped: result.skipped }), "info");
    await Vault.refresh(true);
  };

  Vault.onDialogSubmit = function () {
    var dialog = Vault.dialog;
    if (!active(dialog) || dialog.pending) return;
    dialog.pending = true;
    var handler = dialog.type === "share" ? Vault.submitShareForm
      : dialog.type === "rotate" ? Vault.submitRotateForm
        : dialog.type === "import" ? Vault.submitImportForm
          : dialog.type === "stepup" ? Vault.submitStepUpDialog
            : Vault.submitItemForm;
    Promise.resolve(handler(dialog)).catch(function (error) {
      if (!active(dialog) || error?.name === "AbortError") return;
      if (error && error.code === "step_up_cancelled") return;
      Vault.setDialogError(Vault.errorMessage(error, "vault-error-save",
        "Could not save this change."));
      if (error && error.code === "step_up_failed") {
        var input = document.querySelector('#vault-dialog-form [name="stepup_password"]');
        if (input) {
          input.value = "";
          if (typeof input.focus === "function") input.focus();
        }
      }
    }).finally(function () { dialog.pending = false; });
  };
})(window);

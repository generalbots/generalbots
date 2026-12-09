"use strict";
(function (w) {
  var M = w.GBMigration;
  var sources = [
    ["m365", "Microsoft 365"],
    ["google", "Google Workspace"],
    ["gb_org", "General Bots"]
  ];

  M.beginWizard = function () {
    M.state.page = "wizard";
    M.render();
  };

  M.renderWizard = function () {
    var root = document.querySelector("[data-content]");
    var draft = M.state.draft || { sourceKind: "", dirty: false };
    M.state.draft = draft;
    var options = sources.map(function (source) {
      return '<option value="' + source[0] + '">' + M.escape(source[1]) + '</option>';
    }).join("");

    root.innerHTML = M.heading(M.t("migration-new", "New migration"),
      M.t("migration-create-draft-help", "Choose a source to create a draft job. Saving does not start a migration.")) +
      '<form class="migration-card migration-form" data-wizard novalidate>' +
      '<div class="migration-field"><label>' + M.t("migration-source", "Source") +
      '<select name="source_kind" required><option value="">' +
      M.t("migration-select-source", "Choose a source") + '</option>' + options +
      '</select></label></div><p class="migration-field-error" data-field-error role="alert" hidden></p>' +
      '<div class="migration-wizard-actions"><button class="migration-primary" type="submit">' +
      M.t("migration-save-draft", "Save draft") + '</button></div></form>';

    var form = root.querySelector("[data-wizard]");
    var source = form.querySelector("select");
    var button = form.querySelector('button[type="submit"]');
    var error = form.querySelector("[data-field-error]");
    source.value = draft.sourceKind;
    source.addEventListener("change", function () {
      draft.sourceKind = source.value;
      draft.dirty = true;
      error.hidden = true;
    });
    form.addEventListener("submit", async function (event) {
      event.preventDefault();
      if (draft.saving) return;
      if (!sources.some(function (entry) { return entry[0] === source.value; })) {
        error.textContent = M.t("migration-required-field", "Complete this field before continuing.");
        error.hidden = false;
        source.focus();
        return;
      }

      error.hidden = true;
      draft.saving = true;
      button.disabled = source.disabled = true;
      try {
        await M.request("/api/admin/migrations", {
          method: "POST",
          body: JSON.stringify({ source_kind: source.value })
        });
      } catch (err) {
        error.textContent = err.requestId && err.requestId !== "—" ?
          err.message + " (" + err.requestId + ")" : err.message;
        error.hidden = false;
        return;
      } finally {
        draft.saving = false;
        button.disabled = source.disabled = false;
      }
      M.state.draft = null;
      M.go("jobs");
    });
  };
})(window);

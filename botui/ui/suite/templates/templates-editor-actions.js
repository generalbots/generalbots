"use strict";

/*
 * Message templates — record actions (#3480).
 *
 * Delete, duplicate, export and import for the shared template catalog. Split
 * from the editor so the modal/preview half stays readable; both are mounted by
 * the Campaigns Templates tab through `templates-core.js`.
 */
(function (window) {
  if (window.GBTemplatesActions) return;

  function create(deps) {
    var t = deps.t;
    var state = deps.state;
    var reload = deps.reload;
    var notify = deps.notify;

    function remove(row) {
      var id = row.id || row.template_id;
      if (!id) return;
      var go = function () {
        deps.request("/api/xrm/templates/" + encodeURIComponent(id), { method: "DELETE" })
          .then(function () { return reload(); })
          .catch(function (error) {
            notify(t("templates-delete-failed", "Could not delete the template: {reason}", {
              reason: error && error.message ? error.message : String(error),
            }), true);
          });
      };
      if (window.GBModal && typeof window.GBModal.confirm === "function") {
        window.GBModal.confirm(t("templates-delete-confirm", "Delete this template?"), go);
      } else if (window.gbLogError) {
        window.gbLogError(new Error("GBModal unavailable"), "templates:delete");
      }
    }

    function duplicate(row) {
      var copy = {
        name: (row.name || t("templates-unnamed", "Unnamed")) + " " + t("templates-copy-suffix", "(Copy)"),
        channel: row.channel || "email",
        subject: row.subject || null,
        body: row.body || null,
        ai_prompt: row.ai_prompt || null,
      };
      deps.request("/api/xrm/templates", { method: "POST", body: JSON.stringify(copy) })
        .then(function () { return reload(); })
        .catch(function (error) {
          notify(t("templates-duplicate-failed", "Could not duplicate the template: {reason}", {
            reason: error && error.message ? error.message : String(error),
          }), true);
        });
    }

    function exportAll() {
      var blob = new Blob([JSON.stringify(state.all, null, 2)], { type: "application/json" });
      var link = document.createElement("a");
      link.href = URL.createObjectURL(blob);
      link.download = "templates-export.json";
      link.click();
      URL.revokeObjectURL(link.href);
    }

    function importFile() {
      var input = document.createElement("input");
      input.type = "file";
      input.accept = ".json";
      input.addEventListener("change", function () {
        var file = input.files && input.files[0];
        if (!file) return;
        var reader = new FileReader();
        reader.onload = function (event) {
          var rows;
          try {
            rows = JSON.parse(event.target.result);
            if (!Array.isArray(rows)) throw new Error("not an array");
          } catch (error) {
            if (window.GBToasts && typeof window.GBToasts.show === "function") {
              window.GBToasts.show(t("templates-import-title", "Import"),
                t("templates-invalid-json", "Invalid JSON file"), "error");
            } else if (window.gbLogError) {
              window.gbLogError(error, "templates:import");
            }
            return;
          }
          Promise.all(rows.map(function (row) {
            return deps.request("/api/xrm/templates", {
              method: "POST",
              body: JSON.stringify({
                name: row.name,
                channel: row.channel,
                subject: row.subject,
                body: row.body,
                ai_prompt: row.ai_prompt,
              }),
            });
          })).then(reload, function (error) {
            notify(t("templates-import-failed", "Could not import the file: {reason}", {
              reason: error && error.message ? error.message : String(error),
            }), true);
          });
        };
        reader.readAsText(file);
      });
      input.click();
    }

    return {
      remove: remove,
      duplicate: duplicate,
      exportAll: exportAll,
      importFile: importFile,
    };
  }

  window.GBTemplatesActions = { create: create };
})(window);

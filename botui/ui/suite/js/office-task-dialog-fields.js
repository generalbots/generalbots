"use strict";
/*
 * #3799 — fields and validation notices for the shared Office task dialog.
 *
 * Each field gets a real label, an optional hint, and an error region that is
 * announced next to the input. The caller keeps ownership of the markup by
 * describing fields; this module only builds the accessible scaffold.
 */
var GBOfficeTaskDialogFields = window.GBOfficeTaskDialogFields || (function () {
  function element(tag, className, parent) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (parent) parent.appendChild(node);
    return node;
  }

  function clearError(dialog, entry) {
    if (!entry) return;
    entry.error.textContent = "";
    entry.error.hidden = true;
    if (entry.input.setAttribute) {
      entry.input.setAttribute("aria-invalid", "false");
      entry.input.setAttribute("aria-describedby", entry.describedBy);
    }
  }

  function clearAll(dialog) {
    if (dialog.status) {
      dialog.status.textContent = "";
      dialog.status.hidden = true;
    }
    (dialog.fields || []).forEach(function (entry) { clearError(dialog, entry); });
  }

  function showFieldError(dialog, name, message) {
    var entry = null;
    (dialog.fields || []).forEach(function (candidate) {
      if (!entry && candidate.name === name) entry = candidate;
    });
    if (!entry && dialog.fields && dialog.fields.length === 1) entry = dialog.fields[0];
    if (!entry) return false;
    entry.error.textContent = message;
    entry.error.hidden = false;
    if (entry.input.setAttribute) {
      entry.input.setAttribute("aria-invalid", "true");
      entry.input.setAttribute("aria-describedby", entry.describedBy + " " + entry.error.id);
    }
    return true;
  }

  function showFailure(dialog, failure) {
    if (!failure || !dialog.status) return;
    if (typeof failure === "string") {
      dialog.status.textContent = failure;
      dialog.status.hidden = false;
      if (dialog.fields && dialog.fields.length === 1) {
        showFieldError(dialog, dialog.fields[0].name, failure);
      }
      return;
    }
    if (typeof failure === "object") {
      var first = "";
      Object.keys(failure).forEach(function (name) {
        var message = String(failure[name] || "");
        if (!first) first = message;
        showFieldError(dialog, name, message);
      });
      dialog.status.textContent = first;
      dialog.status.hidden = !first;
    }
  }

  function readValues(dialog) {
    var values = {};
    (dialog.fields || []).forEach(function (entry) {
      values[entry.name] = entry.input.value;
    });
    return values;
  }

  function build(id, body, options) {
    var fields = [];
    (options.fields || []).forEach(function (field, index) {
      if (!field || !field.name) return;
      var name = String(field.name);
      var inputId = id + "-field-" + index + "-" + name;
      var hintId = inputId + "-hint";
      var wrap = element("div", "office-task__field", body);
      var label = element("label", "", wrap);
      label.setAttribute("for", inputId);
      label.textContent = String(field.label || name);
      var input = document.createElement(field.type === "textarea" ? "textarea" : "input");
      input.id = inputId;
      input.name = name;
      if (field.type !== "textarea") input.type = field.type || "text";
      if (field.value !== undefined && field.value !== null) input.value = String(field.value);
      if (field.placeholder) input.setAttribute("placeholder", String(field.placeholder));
      if (field.inputmode) input.setAttribute("inputmode", String(field.inputmode));
      if (field.autocomplete) input.setAttribute("autocomplete", String(field.autocomplete));
      if (field.required) {
        input.required = true;
        input.setAttribute("required", "");
      }
      var describedBy = [];
      var hint = null;
      if (field.hint) {
        hint = element("p", "office-task__hint", wrap);
        hint.id = hintId;
        hint.textContent = String(field.hint);
        describedBy.push(hintId);
      }
      wrap.insertBefore(input, hint || null);
      var error = element("p", "office-task__field-error", wrap);
      error.id = inputId + "-error";
      error.setAttribute("role", "status");
      error.setAttribute("aria-live", "polite");
      error.hidden = true;
      describedBy.push(error.id);
      input.setAttribute("aria-describedby", describedBy.join(" "));
      fields.push({
        name: name,
        input: input,
        error: error,
        describedBy: describedBy.join(" "),
      });
    });
    return fields;
  }

  return {
    build: build,
    clearAll: clearAll,
    clearField: function (dialog, entry) { clearError(dialog, entry); },
    showFailure: showFailure,
    readValues: readValues,
  };
})();

window.GBOfficeTaskDialogFields = GBOfficeTaskDialogFields;

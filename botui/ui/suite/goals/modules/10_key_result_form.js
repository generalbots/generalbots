// #4271 — one compact key-result authoring/edit form. The old two prompts
// replaced explicit zero with the 100 fallback and omitted metric_type. This
// form preserves blank vs zero, accepts finite pt-BR/English decimals, keeps
// the selected scoring mode and never closes on a validation failure.
(function (app) {
  "use strict";

  const { state, escapeHtml, showNotification } = app;

  function t(key, fallback, params) {
    if (typeof app.t === "function") return app.t(key, fallback, params);
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function field(labelKey, labelFallback, control) {
    return '<div class="form-group"><label>' + escapeHtml(t(labelKey, labelFallback)) +
      "</label>" + control + "</div>";
  }

  function option(value, labelKey, labelFallback, selected) {
    return '<option value="' + escapeHtml(value) + '"' +
      (String(selected || "") === value ? " selected" : "") + ">" +
      escapeHtml(t(labelKey, labelFallback)) + "</option>";
  }

  function closeForm() {
    if (typeof app.closeCreateObjectiveModal === "function") {
      app.closeCreateObjectiveModal();
      return;
    }
    var host = document.getElementById("goals-modal");
    if (host) {
      host.innerHTML = "";
      host.classList.remove("open");
    }
  }

  function formValue(form, name) {
    var fieldNode = form.querySelector('[name="' + name + '"]');
    return fieldNode ? String(fieldNode.value == null ? "" : fieldNode.value).trim() : "";
  }

  function clearFormError(form) {
    var region = form.querySelector(".key-result-error");
    if (region) {
      region.hidden = true;
      region.textContent = "";
    }
    form.querySelectorAll("[aria-invalid]").forEach(function (node) {
      node.removeAttribute("aria-invalid");
    });
  }

  function showFormError(form, message, fieldName) {
    var region = form.querySelector(".key-result-error");
    if (region) {
      region.hidden = false;
      region.textContent = message;
    }
    var control = fieldName ? form.querySelector('[name="' + fieldName + '"]') : null;
    if (control) {
      control.setAttribute("aria-invalid", "true");
      if (typeof control.focus === "function") control.focus();
    }
    if (typeof app.announce === "function") app.announce(message);
  }

  function collectKeyResultForm(form) {
    var title = formValue(form, "title");
    if (!title) {
      return { ok: false, field: "title", messageKey: "goals-key-result-title-required",
        fallback: "A key result needs a title." };
    }
    var targetRaw = formValue(form, "target_value");
    if (targetRaw === "") {
      return { ok: false, field: "target_value", messageKey: "goals-key-result-target-required",
        fallback: "Enter a target value." };
    }
    var target = app.parseDecimalInput(targetRaw);
    if (target === null) {
      return { ok: false, field: "target_value", messageKey: "goals-key-result-invalid-number",
        fallback: "Enter a finite number." };
    }
    var startRaw = formValue(form, "start_value");
    var start;
    if (startRaw !== "") {
      start = app.parseDecimalInput(startRaw);
      if (start === null) {
        return { ok: false, field: "start_value", messageKey: "goals-key-result-invalid-number",
          fallback: "Enter a finite number." };
      }
    }
    var weightRaw = formValue(form, "weight");
    var weight;
    if (weightRaw !== "") {
      weight = app.parseDecimalInput(weightRaw);
      if (weight === null) {
        return { ok: false, field: "weight", messageKey: "goals-key-result-invalid-number",
          fallback: "Enter a finite number." };
      }
      if (weight <= 0) {
        return { ok: false, field: "weight", messageKey: "goals-key-result-weight-invalid",
          fallback: "Weight must be a finite number greater than zero." };
      }
    }
    return {
      ok: true,
      values: {
        title: title,
        metric_type: formValue(form, "metric_type") || "number",
        scoring_type: formValue(form, "scoring_type") || "linear",
        start_value: start,
        target_value: target,
        unit: formValue(form, "unit"),
        weight: weight,
        due_date: formValue(form, "due_date"),
      },
    };
  }

  function buildCreatePayload(values) {
    var payload = {
      title: values.title,
      metric_type: values.metric_type,
      scoring_type: values.scoring_type,
      target_value: values.target_value,
    };
    if (values.start_value !== undefined) payload.start_value = values.start_value;
    if (values.weight !== undefined) payload.weight = values.weight;
    if (values.unit) payload.unit = values.unit;
    if (values.due_date) payload.due_date = values.due_date;
    return payload;
  }

  function buildUpdatePayload(values) {
    var payload = {
      title: values.title,
      metric_type: values.metric_type,
      scoring_type: values.scoring_type,
      target_value: values.target_value,
      unit: values.unit,
      due_date: values.due_date || null,
    };
    if (values.start_value !== undefined) payload.start_value = values.start_value;
    if (values.weight !== undefined) payload.weight = values.weight;
    return payload;
  }

  function openKeyResultForm(objectiveId, keyResult) {
    var host = document.getElementById("goals-modal");
    if (!host) return false;
    var editing = !!(keyResult && keyResult.id);
    var kr = keyResult || {};
    var metric = kr.metric_type || "number";
    var scoring = kr.scoring_type || "linear";
    var start = app.formatDecimalInput(kr.start_value);
    var target = kr.target_value === null || kr.target_value === undefined
      ? "" : app.formatDecimalInput(kr.target_value);
    var unit = kr.unit || "";
    var weight = kr.weight === null || kr.weight === undefined
      ? "1" : app.formatDecimalInput(kr.weight);
    var due = kr.due_date ? String(kr.due_date).slice(0, 10) : "";
    host.classList.add("open");
    host.innerHTML =
      '<div class="modal-header"><h3>' +
        escapeHtml(t(editing ? "goals-key-result-form-edit" : "goals-key-result-form-create",
          editing ? "Edit key result" : "New key result")) +
        '</h3><button class="btn-close" type="button" data-key-result-cancel aria-label="' +
        escapeHtml(t("goals-key-result-close", "Close")) + '">&times;</button></div>' +
      '<form class="objective-form key-result-form" id="key-result-form" novalidate>' +
        field("goals-key-result-title", "Title",
          '<input type="text" id="kr-title" name="title" required value="' +
          escapeHtml(editing ? kr.title || "" : "") + '" />') +
        '<div class="form-row">' +
          field("goals-key-result-metric", "Metric type",
            '<select id="kr-metric-type" name="metric_type">' +
            option("number", "goals-key-result-metric-number", "Number", metric) +
            option("percentage", "goals-key-result-metric-percentage", "Percentage", metric) +
            option("currency", "goals-key-result-metric-currency", "Currency", metric) +
            option("boolean", "goals-key-result-metric-boolean", "Boolean", metric) +
            "</select>") +
          field("goals-key-result-scoring", "Scoring mode",
            '<select id="kr-scoring-type" name="scoring_type">' +
            option("linear", "goals-key-result-scoring-linear", "Higher is better (linear)", scoring) +
            option("inverse", "goals-key-result-scoring-inverse", "Lower is better (inverse)", scoring) +
            option("percentage", "goals-key-result-scoring-percentage", "Percentage of target", scoring) +
            option("binary", "goals-key-result-scoring-binary", "Binary (reached or not)", scoring) +
            "</select>") +
        "</div>" +
        '<div class="form-row">' +
          field("goals-key-result-baseline", "Baseline",
            '<input type="text" inputmode="decimal" autocomplete="off" id="kr-start-value" name="start_value" value="' +
            escapeHtml(start) + '" />') +
          field("goals-key-result-target", "Target",
            '<input type="text" inputmode="decimal" autocomplete="off" id="kr-target-value" name="target_value" required value="' +
            escapeHtml(target) + '" />') +
        "</div>" +
        '<div class="form-row">' +
          field("goals-key-result-unit", "Unit",
            '<input type="text" id="kr-unit" name="unit" value="' + escapeHtml(unit) + '" />') +
          field("goals-key-result-weight", "Weight",
            '<input type="text" inputmode="decimal" autocomplete="off" id="kr-weight" name="weight" value="' +
            escapeHtml(weight) + '" />') +
          field("goals-key-result-due", "Due date",
            '<input type="date" id="kr-due-date" name="due_date" value="' + escapeHtml(due) + '" />') +
        "</div>" +
        '<p class="key-result-error" role="alert" hidden></p>' +
        '<div class="form-actions"><button type="button" class="btn btn-secondary" data-key-result-cancel>' +
          escapeHtml(t("goals-key-result-cancel", "Cancel")) + "</button>" +
          '<button type="submit" class="btn btn-primary">' +
          escapeHtml(t("goals-key-result-save", "Save key result")) + "</button></div>" +
      "</form>";
    var form = document.getElementById("key-result-form");
    if (!form) return false;
    form.__objectiveId = objectiveId;
    form.__editingId = editing ? keyResult.id : "";
    host.querySelectorAll("[data-key-result-cancel]").forEach(function (button) {
      button.addEventListener("click", closeForm);
    });
    form.addEventListener("submit", function (event) {
      event.preventDefault();
      submitForm(form, editing ? keyResult : null);
    });
    var title = form.querySelector('[name="title"]');
    if (title && typeof title.focus === "function") title.focus();
    return true;
  }

  async function readRefusal(response) {
    try {
      var body = await response.json();
      return {
        status: response.status,
        code: (body && (body.code || body.error)) || null,
        reason: (body && body.reason) || null,
      };
    } catch (error) {
      return { status: response.status, code: null, reason: null };
    }
  }

  function refusalMessage(result, editing) {
    var code = result && (result.code || result.error);
    if (code === "commitment_change_requires_revision") {
      return t("goals-commitment-locked",
        "Approved targets can only change through a proposed revision.");
    }
    if (code === "archived_read_only") {
      return t("goals-commitment-readonly", "Archived goals are read-only.");
    }
    if (code === "title_required") {
      return t("goals-key-result-title-required", "A key result needs a title.");
    }
    if (code === "weight_invalid") {
      return t("goals-key-result-weight-invalid",
        "Weight must be a finite number greater than zero.");
    }
    if (code === "target_value_not_finite" || code === "start_value_not_finite" ||
        code === "current_value_not_finite") {
      return t("goals-key-result-invalid-number", "Enter a finite number.");
    }
    return editing
      ? t("goals-key-result-update-failed", "Could not update the key result.")
      : t("goals-key-result-add-failed", "Could not add the key result.");
  }

  async function updateKeyResult(keyResultId, data) {
    try {
      var response = await fetch("/api/goals/key-results/" + encodeURIComponent(keyResultId), {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(data),
      });
      if (response.ok) {
        showNotification(t("goals-key-result-updated", "Key result updated."), "success");
        closeForm();
        if (typeof app.loadObjectives === "function") {
          try { await app.loadObjectives(); } catch (error) { /* refresh is best effort */ }
        }
        if (state.selectedObjective && typeof app.hydrateKeyResults === "function") {
          app.hydrateKeyResults(state.selectedObjective);
        }
        if (document.body) document.body.dispatchEvent(new Event("objectiveUpdated"));
        return { ok: true };
      }
      return Object.assign({ ok: false }, await readRefusal(response));
    } catch (error) {
      console.error("Failed to update key result:", error);
      return { ok: false, status: 0, code: null, reason: null };
    }
  }

  async function submitForm(form, keyResult) {
    clearFormError(form);
    var collected = collectKeyResultForm(form);
    if (!collected.ok) {
      showFormError(form, t(collected.messageKey, collected.fallback), collected.field);
      return;
    }
    var editing = !!(keyResult && keyResult.id);
    var payload = editing
      ? buildUpdatePayload(collected.values)
      : buildCreatePayload(collected.values);
    var result = editing
      ? await updateKeyResult(keyResult.id, payload)
      : await app.createKeyResult(form.__objectiveId, payload);
    if (result && result.ok) return;
    showFormError(form, refusalMessage(result, editing), null);
  }

  function findKeyResult(keyResultId) {
    var objectives = (state && state.objectives) || [];
    for (var i = 0; i < objectives.length; i += 1) {
      var list = objectives[i].key_results || [];
      for (var j = 0; j < list.length; j += 1) {
        if (String(list[j].id) === String(keyResultId)) {
          return { objectiveId: objectives[i].id, keyResult: list[j] };
        }
      }
    }
    var selected = state && state.selectedObjective;
    if (selected) {
      var selectedList = selected.key_results || [];
      for (var k = 0; k < selectedList.length; k += 1) {
        if (String(selectedList[k].id) === String(keyResultId)) {
          return { objectiveId: selected.id, keyResult: selectedList[k] };
        }
      }
    }
    return null;
  }

  function editKeyResult(keyResultId) {
    var found = findKeyResult(keyResultId);
    if (!found) return false;
    return openKeyResultForm(found.objectiveId, found.keyResult);
  }

  document.addEventListener("click", function (event) {
    var trigger = event.target && event.target.closest
      ? event.target.closest("[data-kr-edit]")
      : null;
    if (!trigger) return;
    event.preventDefault();
    editKeyResult(trigger.getAttribute("data-kr-edit"));
  });

  Object.assign(app, {
    openKeyResultForm,
    editKeyResult,
    updateKeyResult,
    collectKeyResultForm,
    buildCreatePayload,
    buildUpdatePayload,
  });
  window.editKeyResult = editKeyResult;
})(window.__gbGoals = window.__gbGoals || {});

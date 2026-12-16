/* #4062 — Inspection view: source cards, numbered marks, observations and mount. */
(function (global) {
  "use strict";

  var panel = global.GBVisionInspectionPanel;
  var api = global.GBVisionInspection;
  if (!panel || !api || typeof document === "undefined") return;

  var t = panel.t;
  var el = panel.el;
  var state = panel.state;

  function addMark(sourceId, x, y, size) {
    var mark = api.markAtDisplayed(state.draft, sourceId, x, y, size || 0.14, {});
    if (!mark) return;
    state.selectedMark = mark.id;
    state.selectedSource = sourceId;
    panel.persist();
    panel.refresh();
    var input = document.querySelector('[data-mark-label="' + mark.id + '"]');
    if (input) input.focus();
  }

  function removeSource(source) {
    var linked = api.linkedObservations(state.draft, source.id).length;
    var warning = t("vision-inspect-remove-warning",
      "{count} observation(s) are linked to this view. Remove the view and its observations?",
      { count: linked });
    if (linked && typeof global.confirm === "function" && !global.confirm(warning)) return;
    api.removeSource(state.draft, source.id);
    state.selectedMark = null;
    state.selectedSource = null;
    panel.persist();
    panel.refresh();
    panel.status(t("vision-inspect-removed", "View removed."), "warn");
  }

  function renderMarks(card, source) {
    var list = el("div", { className: "vision-inspection-marks" });
    api.numberedMarks(state.draft).forEach(function (item) {
      if (String(item.source.id) !== String(source.id)) return;
      var mark = item.mark;
      var row = el("div", { className: "vision-inspection-mark" });
      row.appendChild(el("span", { className: "vision-inspection-mark-number" }, String(item.number)));
      var input = el("input", {
        type: "text", "data-mark-label": mark.id,
        "aria-label": t("vision-inspect-observation", "Observation") + " " + item.number,
        value: mark.label || ""
      });
      input.addEventListener("change", function () {
        api.setMarkLabel(state.draft, mark.id, input.value);
        panel.persist();
      });
      row.appendChild(input);
      row.appendChild(el("span", { className: "vision-inspection-origin" },
        mark.origin === "suggestion"
          ? t("vision-inspect-origin-suggestion", "Proposed automatically")
          : t("vision-inspect-origin-human", "Marked by a person")));
      var remove = el("button", { type: "button", className: "btn btn-sm" },
        t("action-remove", "Remove"));
      remove.addEventListener("click", function () {
        api.removeMark(state.draft, mark.id);
        if (state.selectedMark === mark.id) state.selectedMark = null;
        panel.persist();
        panel.refresh();
      });
      row.appendChild(remove);
      list.appendChild(row);
    });
    card.appendChild(list);
  }

  function renderStage(card, source) {
    var rotation = Number(source.rotation) || 0;
    var width = Number(source.width) || 4;
    var height = Number(source.height) || 3;
    var ratio = rotation === 90 || rotation === 270
      ? height + " / " + width
      : width + " / " + height;
    var stage = el("div", {
      className: "vision-inspection-stage",
      style: "aspect-ratio: " + ratio,
      role: "button", tabindex: "0",
      "aria-label": api.roleLabel(source.role) + " · " + source.name + " · " +
        t("vision-inspect-mark-hint", "Click the photo to mark what you observed.")
    });
    var canvas = el("div", {
      className: "vision-inspection-canvas",
      style: "transform: rotate(" + rotation + "deg)"
    });
    canvas.appendChild(el("img", {
      src: source.data_url,
      alt: api.roleLabel(source.role) + " · " + source.name
    }));
    var layer = el("div", { className: "vision-inspection-annotations", "aria-hidden": "true" });
    api.numberedMarks(state.draft).forEach(function (item) {
      if (String(item.mark.source_id) !== String(source.id)) return;
      var rect = item.mark.rect || {};
      var box = el("span", {
        className: "vision-inspection-callout" + (item.mark.id === state.selectedMark ? " selected" : ""),
        style: "left:" + (rect.x * 100) + "%;top:" + (rect.y * 100) + "%;width:" +
          (rect.width * 100) + "%;height:" + (rect.height * 100) + "%"
      });
      box.appendChild(el("span", { className: "vision-inspection-callout-number" }, String(item.number)));
      layer.appendChild(box);
    });
    canvas.appendChild(layer);
    stage.appendChild(canvas);
    stage.addEventListener("click", function (event) {
      var box = stage.getBoundingClientRect();
      if (!box.width || !box.height) return;
      addMark(source.id, (event.clientX - box.left) / box.width, (event.clientY - box.top) / box.height);
    });
    stage.addEventListener("keydown", function (event) {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        addMark(source.id, 0.5, 0.5);
        return;
      }
      if (event.key.indexOf("Arrow") !== 0) return;
      var selected = (state.draft.marks || []).filter(function (mark) {
        return mark.id === state.selectedMark && String(mark.source_id) === String(source.id);
      })[0];
      if (!selected) return;
      event.preventDefault();
      var step = event.shiftKey ? 0.04 : 0.01;
      var rect = Object.assign({}, selected.rect);
      if (event.key === "ArrowLeft") rect.x -= step;
      if (event.key === "ArrowRight") rect.x += step;
      if (event.key === "ArrowUp") rect.y -= step;
      if (event.key === "ArrowDown") rect.y += step;
      api.moveMark(state.draft, selected.id, rect);
      panel.persist();
      panel.refresh();
    });
    card.appendChild(stage);
    card.appendChild(el("p", { className: "vision-inspection-hint" },
      t("vision-inspect-mark-hint", "Click the photo to mark what you observed.")));
    var centre = el("button", { type: "button", className: "btn btn-sm" },
      t("vision-inspect-add-mark", "Add mark at centre"));
    centre.addEventListener("click", function () { addMark(source.id, 0.5, 0.5); });
    card.appendChild(centre);
  }

  function renderSources() {
    var host = document.getElementById("visionInspectionSources");
    if (!host) return;
    host.innerHTML = "";
    (state.draft.sources || []).forEach(function (source) {
      var card = el("article", { className: "vision-inspection-view", "data-source-id": source.id });
      var head = el("div", { className: "vision-inspection-view-head" });
      head.appendChild(el("strong", { className: "vision-inspection-view-name" }, source.name));
      var role = el("select", { "aria-label": t("vision-inspect-role", "View") });
      api.ROLES.forEach(function (name) {
        var option = el("option", { value: name }, api.roleLabel(name));
        if (source.role === name) option.selected = true;
        role.appendChild(option);
      });
      role.addEventListener("change", function () {
        api.setSourceRole(state.draft, source.id, role.value);
        panel.persist();
        panel.refresh();
      });
      head.appendChild(role);
      var review = el("button", { type: "button", className: "btn btn-sm" },
        source.review === "reviewed"
          ? t("vision-inspect-status-confirmed", "Confirmed")
          : t("vision-inspect-status-pending", "Needs review"));
      review.setAttribute("aria-pressed", source.review === "reviewed" ? "true" : "false");
      review.addEventListener("click", function () {
        api.setSourceReview(state.draft, source.id,
          source.review === "reviewed" ? "pending" : "reviewed");
        panel.persist();
        panel.refresh();
      });
      head.appendChild(review);
      var rotate = el("button", { type: "button", className: "btn btn-sm" },
        t("vision-inspect-rotate", "Rotate view"));
      rotate.addEventListener("click", function () {
        api.rotateSource(state.draft, source.id, 90);
        panel.persist();
        panel.refresh();
      });
      head.appendChild(rotate);
      var remove = el("button", { type: "button", className: "btn btn-sm" },
        t("action-remove", "Remove"));
      remove.addEventListener("click", function () { removeSource(source); });
      head.appendChild(remove);
      card.appendChild(head);
      renderStage(card, source);
      renderMarks(card, source);
      card.appendChild(el("p", { className: "vision-inspection-view-state" },
        source.review === "reviewed"
          ? t("vision-inspect-status-confirmed", "Confirmed")
          : t("vision-inspect-status-pending", "Needs review")));
      host.appendChild(card);
    });
    if (!(state.draft.sources || []).length) {
      host.appendChild(el("p", { className: "vision-inspection-empty" },
        t("vision-inspect-no-views", "Add a front and a side view to begin.")));
    }
  }

  function renderObservationForm() {
    var select = document.getElementById("visionInspectionMark");
    if (!select) return;
    select.innerHTML = "";
    select.appendChild(el("option", { value: "" }, t("vision-inspect-whole-view", "Whole view")));
    api.numberedMarks(state.draft).forEach(function (item) {
      var label = t("vision-inspect-mark-option", "Mark {number} · {view}",
        { number: item.number, view: api.roleLabel(item.source.role) });
      var option = el("option", { value: item.mark.id }, label);
      if (item.mark.id === state.selectedMark) option.selected = true;
      select.appendChild(option);
    });
  }

  function renderObservations() {
    var host = document.getElementById("visionInspectionObservations");
    if (!host) return;
    host.innerHTML = "";
    (state.draft.observations || []).forEach(function (entry) {
      var source = (state.draft.sources || []).filter(function (item) {
        return String(item.id) === String(entry.source_id);
      })[0];
      var item = el("li", { className: "vision-inspection-observation" });
      item.appendChild(el("p", { className: "vision-inspection-observation-text" }, entry.text));
      item.appendChild(el("p", { className: "vision-inspection-meta" },
        source ? api.roleLabel(source.role) : ""));
      var toggle = el("button", { type: "button", className: "btn btn-sm" },
        entry.review === "confirmed"
          ? t("vision-inspect-status-confirmed", "Confirmed")
          : t("vision-inspect-status-pending", "Needs review"));
      toggle.setAttribute("aria-pressed", entry.review === "confirmed" ? "true" : "false");
      toggle.addEventListener("click", function () {
        api.setObservationReview(state.draft, entry.id,
          entry.review === "confirmed" ? api.REVIEW.pending : api.REVIEW.confirmed);
        panel.persist();
        panel.refresh();
      });
      item.appendChild(toggle);
      var remove = el("button", { type: "button", className: "btn btn-sm" },
        t("action-remove", "Remove"));
      remove.addEventListener("click", function () {
        api.removeObservation(state.draft, entry.id);
        panel.persist();
        panel.refresh();
      });
      item.appendChild(remove);
      host.appendChild(item);
    });
  }

  function addObservationFromForm() {
    var text = document.getElementById("visionInspectionText");
    var marker = document.getElementById("visionInspectionMark");
    if (!state.draft || !text) return;
    var markId = marker && marker.value ? marker.value : null;
    var linked = markId ? state.draft.marks.filter(function (entry) {
      return entry.id === markId;
    })[0] : null;
    var sourceId = linked ? linked.source_id :
      (state.selectedSource || (state.draft.sources[0] || {}).id);
    var observation = api.addObservation(state.draft, {
      source_id: sourceId,
      mark_id: markId,
      text: text.value,
      author: ""
    });
    if (!observation) return;
    text.value = "";
    panel.persist();
    panel.refresh();
  }

  panel.addMark = addMark;
  panel.renderSources = renderSources;
  panel.renderObservationForm = renderObservationForm;
  panel.renderObservations = renderObservations;
  panel.addObservationFromForm = addObservationFromForm;
  panel.mount();
})(typeof window !== "undefined" ? window : globalThis);

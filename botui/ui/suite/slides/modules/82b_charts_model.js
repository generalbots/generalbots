"use strict";
(function (window) {
  var C = (window.GBSlidesCharts = window.GBSlidesCharts || {});
  var E = (C.editor = C.editor || {});
  var U = C.ui;
  var S = C.style;

  // #4188 — imported chart elements live in the deck model as chart_data. The
  // local chart store never saw them, so the chart button used to open a fresh
  // Q1/Q2/Q3 sample instead of the selected imported chart. Read the model,
  // edit its categories/series, and persist through element/update.
  function chartAuthHeaders(base) {
    var headers = Object.assign({ "Content-Type": "application/json" }, base || {});
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      headers = security.buildAuthHeaders(headers);
    }
    if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    return headers;
  }
  E.renderModelPreview = function (node, data) {
    if (!node) return;
    if (typeof C.build === "function" && typeof C.materialize === "function") {
      try {
        var built = C.materialize(C.build(E.fromModel(data, 0), { width: 520, height: 310 }));
        if (built) {
          node.textContent = "";
          node.appendChild(built);
          return;
        }
      } catch (error) {
        /* fall through to the compact bar preview */
      }
    }
    var labels = Array.isArray(data.labels) ? data.labels : [];
    var datasets = Array.isArray(data.datasets) ? data.datasets : [];
    var max = 0;
    datasets.forEach(function (series) {
      (series.data || []).forEach(function (value) {
        var n = Math.abs(Number(value) || 0);
        if (n > max) max = n;
      });
    });
    if (max <= 0) max = 1;
    var palette = (S && S.DEFAULT_PALETTE) ||
      ["#FFA65B", "#9CBDFE", "#64D7A6", "#64D3C6", "#C0B0FE", "#FFA095"];
    var groups = labels.map(function (label, index) {
      var bars = datasets.map(function (series, seriesIndex) {
        var value = Number((series.data || [])[index] || 0);
        var pct = Math.max(0, Math.min(100, Math.abs(value) / max * 100));
        return '<div style="flex:1;display:flex;flex-direction:column;justify-content:flex-end;align-items:center;height:100%;">' +
          '<div style="width:70%;height:' + pct.toFixed(2) + '%;background:' +
          (series.color || palette[seriesIndex % palette.length]) + ';border-radius:2px 2px 0 0;"></div></div>';
      }).join("");
      return '<div style="flex:1;display:flex;flex-direction:column;justify-content:flex-end;align-items:center;height:100%;">' +
        '<div style="display:flex;align-items:flex-end;gap:2px;flex:1;width:100%;justify-content:center;">' + bars + '</div>' +
        '<span style="font-size:10px;color:#475569;">' + String(label)
          .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;") + '</span></div>';
    }).join("");
    node.innerHTML = '<div style="width:100%;height:100%;display:flex;flex-direction:column;gap:4px;padding:4px;box-sizing:border-box;">' +
      '<div style="font-weight:600;font-size:13px;color:#0f172a;"></div>' +
      '<div style="flex:1;display:flex;align-items:flex-end;gap:6px;min-height:40px;">' + groups + '</div></div>';
  };

  function deckRevisionOf(deckJson) {
    if (!deckJson || typeof deckJson !== "object") return null;
    var value = deckJson.model_revision !== undefined ? deckJson.model_revision
      : (deckJson.revision !== undefined ? deckJson.revision : deckJson.updated_at);
    if (typeof value === "number" && isFinite(value)) return value;
    if (typeof value === "string" && value.trim()) {
      if (/^\d+$/.test(value.trim())) return Number(value.trim());
      var parsed = Date.parse(value);
      if (isFinite(parsed)) return parsed;
    }
    return null;
  }

  E.openModel = function (elementId, slideIndex) {
    var deck = C.deckId();
    var slide = C.num(slideIndex, 0);
    function loadElement() {
      return fetch('/api/slides/load?id=' + encodeURIComponent(deck), {
        headers: { Accept: "application/json" }, credentials: "same-origin"
      }).then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      }).then(function (deckJson) {
        var slideObj = deckJson && deckJson.slides ? deckJson.slides[slide] : null;
        var element = slideObj && Array.isArray(slideObj.elements)
          ? slideObj.elements.filter(function (item) { return item.id === elementId; })[0] : null;
        if (!element || !element.content || !element.content.chart_data) {
          throw new Error("chart element not found");
        }
        element.__deckRevision = deckRevisionOf(deckJson);
        return element;
      });
    }
    function failureOutcome(error) {
      return {
        ok: false,
        code: error && error.code ? error.code : "save-failed",
        message: error && error.message ? error.message : "save failed"
      };
    }
    return loadElement().then(function (element) {
      var working = E.fromModel(element.content.chart_data, slide);
      var existing = C.clone(working);
      existing.__modelElementId = elementId;
      existing.__modelSlide = slide;
      var holder = {};
      holder.currentElement = element;
      holder.currentRevision = element.__deckRevision;
      holder.elementId = elementId;
      function columnPreview(api) {
        if (!C.columnChart || typeof C.columnChart.preview !== "function") return;
        var original = holder.currentElement && holder.currentElement.content
          && holder.currentElement.content.chart_data
          ? String(holder.currentElement.content.chart_data.chart_type || "column").toLowerCase()
          : "column";
        if (original !== "column" && String(working.type || "").toLowerCase() !== "column") return;
        var geometry = typeof C.columnChart.elementGeometry === "function"
          ? C.columnChart.elementGeometry(holder.currentElement || element)
          : { x: element.x, y: element.y, width: element.width, height: element.height, rotation: element.rotation };
        C.columnChart.preview(working, geometry, holder, function (outcome) {
          if (!outcome || !outcome.ok) {
            if (typeof C.columnChart.statusFor === "function") C.columnChart.statusFor(api, outcome);
          } else {
            api.setStatus("slides-charts-status-preview", "Preview updated");
          }
        }, elementId);
        if (holder.columnOutcome && !holder.columnOutcome.ok &&
            typeof C.columnChart.statusFor === "function") {
          C.columnChart.statusFor(api, holder.columnOutcome);
        }
      }
      var dialog = U.openDialog({
        titleKey: "slides-charts-title",
        titleFallback: "Chart editor",
        onBuild: function (api) {
          holder.api = api;
          holder.redraw = function (structure) {
            if (structure === true) {
              api.body.textContent = "";
              E.compose(api, working, existing, holder);
              columnPreview(api);
              return;
            }
            if (typeof holder.refreshPreview === "function") holder.refreshPreview();
            if (typeof holder.refreshA11y === "function") holder.refreshA11y();
            api.setStatus("slides-charts-status-preview", "Preview updated");
            if (C.binding && typeof C.binding.preview === "function") {
              C.binding.preview(holder.currentElement || existing, working, holder, api);
            }
            columnPreview(api);
          };
          api.addButton("slides-charts-save", "Save chart", function () {
            loadElement().then(function (current) {
              holder.currentElement = current;
              holder.currentRevision = current.__deckRevision;
              function persistUpdated() {
                var before = JSON.parse(JSON.stringify(current));
                var updated = JSON.parse(JSON.stringify(current));
                updated.content.chart_data = E.toModel(working);
                if (C.binding && typeof C.binding.preview === "function") {
                  C.binding.preview(current, working, holder, null);
                }
                var requestBody = {
                  presentation_id: deck, slide_index: slide, element: updated
                };
                if (holder.currentRevision !== null && holder.currentRevision !== undefined) {
                  requestBody.expected_revision = holder.currentRevision;
                }
                return fetch("/api/slides/element/update", {
                  method: "POST",
                  credentials: "same-origin",
                  headers: chartAuthHeaders(),
                  body: JSON.stringify(requestBody)
                }).then(function (response) {
                  if (!response.ok) {
                    if (response.status === 409 && typeof response.json === "function") {
                      return response.json().catch(function () { return {}; }).then(function (body) {
                        var stale = new Error(body && body.error ? body.error : "stale revision");
                        stale.code = body && body.code ? body.code : "stale_revision";
                        throw stale;
                      });
                    }
                    throw new Error("HTTP " + response.status);
                  }
                  return response.json().catch(function () { return {}; }).then(function (savedBody) {
                    if (savedBody && savedBody.model_revision !== undefined) {
                      holder.currentRevision = savedBody.model_revision;
                    }
                    if (window.SlidesUndo && typeof window.SlidesUndo.recordElementChange === "function") {
                      window.SlidesUndo.recordElementChange(elementId, before, updated, slide);
                    }
                    var node = document.querySelector('#slide-canvas .sl-element[data-id="' + elementId + '"]');
                    if (node) E.renderModelPreview(node, updated.content.chart_data);
                    holder.saved = working;
                    api.setStatus("slides-charts-status-saved", "Chart saved");
                  });
                });
              }
              var original = current.content.chart_data
                ? String(current.content.chart_data.chart_type || "column").toLowerCase()
                : "column";
              var needsColumn = original === "column" ||
                String(working.type || "").toLowerCase() === "column";
              if (!needsColumn || !C.columnChart || typeof C.columnChart.validate !== "function") {
                return persistUpdated();
              }
              return C.columnChart.validate(working, C.columnChart.elementGeometry(current))
                .then(function (outcome) {
                  if (!outcome || !outcome.ok) {
                    if (typeof C.columnChart.statusFor === "function") C.columnChart.statusFor(api, outcome);
                    var refused = new Error(outcome && outcome.message ? outcome.message : "chart refused");
                    refused.code = outcome && outcome.code;
                    refused.outcome = outcome;
                    throw refused;
                  }
                  return persistUpdated();
                });
            }).catch(function (error) {
              if (error && error.outcome && C.columnChart && typeof C.columnChart.statusFor === "function") {
                C.columnChart.statusFor(api, error.outcome);
              } else if (C.columnChart && typeof C.columnChart.statusFor === "function") {
                C.columnChart.statusFor(api, failureOutcome(error));
              } else {
                api.setStatus("slides-charts-status-invalid", "Could not save this chart.");
              }
            });
          }, "primary");
          api.addButton("slides-charts-close", "Close", function () { api.close(); });
          holder.redraw(true);
        }
      });
      holder.dialog = dialog;
      return dialog;
    }).catch(function () {
      if (typeof C.tr === "function") {
        C.tr("slides-charts-model-missing", "Select an imported chart on the slide to edit it.");
      }
      return null;
    });
  };
})(typeof window !== "undefined" ? window : globalThis);

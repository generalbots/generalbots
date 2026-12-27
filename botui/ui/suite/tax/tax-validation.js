"use strict";

// #3518 — document validation, reporting-period context and submission state.
//
// Validation runs before the request: a rejected document never reaches the
// service. The summary links to each field, the first invalid field takes
// focus, and the submission region separates checking, submitting, accepted,
// rejected and downloadable states.
(function (window) {
  if (window.GBTaxValidation) return;

  var TAB_LABELS = {
    nfe: ["tax-tab-nfe", "NF-e"],
    nfse: ["tax-tab-nfse", "NFS-e"],
    cte: ["tax-tab-cte", "CT-e"],
    sped: ["tax-tab-sped", "SPED"]
  };

  // The document forms live in modals outside the tab panels, so a draft must
  // name its fields explicitly; reading only the active panel would snapshot
  // the tables and lose everything the user typed.
  var DRAFT_FIELDS = {
    nfe: ["nfeDestinatario", "nfeCfop", "nfeIcms", "nfeIpi", "nfePis", "nfeCofins"],
    nfse: ["nfseTomador", "nfseDescricao", "nfseValor", "nfseCodigoServico", "nfseIss"],
    cte: ["cteRemetente", "cteDestinatario", "cteOrigem", "cteDestino", "ctePeso", "cteValorFrete", "cteModalidade"],
    sped: []
  };

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function label(tab) {
    var entry = TAB_LABELS[tab] || [tab, tab];
    return t(entry[0], entry[1]);
  }

  function period() {
    var now = new Date();
    var month = now.toLocaleDateString(undefined, { month: "long" });
    return month + " " + now.getFullYear();
  }

  function closeDialog(overlay) {
    if (!overlay || !overlay.classList.contains("active")) return;
    overlay.classList.remove("active");
    var status = overlay.querySelector("#taxSubmitStatus");
    var app = overlay.closest(".tax-app");
    var context = app.querySelector("#taxContext");
    var background = app.querySelector(".tax-scroll");
    if (background) background.inert = false;
    if (status && context) context.after(status);
    clearErrors();
    var trigger = overlay.returnFocus;
    overlay.returnFocus = null;
    if (trigger && trigger.isConnected) trigger.focus();
  }

  function bindDialogs(root) {
    var summary = root.querySelector("#taxErrorSummary");
    ["Nfe", "Nfse", "Cte"].forEach(function (kind) {
      var trigger = root.querySelector("#btnEmitir" + kind);
      var overlay = root.querySelector("#" + kind.toLowerCase() + "Modal");
      if (!trigger || !overlay) return;
      var dialog = overlay.querySelector(".modal");
      trigger.addEventListener("click", function () {
        if (root.querySelector(".modal-overlay.active")) return;
        overlay.returnFocus = trigger;
        var background = root.querySelector(".tax-scroll");
        if (background) background.inert = true;
        if (summary) dialog.querySelector(".modal-body").prepend(summary);
        overlay.classList.add("active");
        dialog.scrollTop = 0;
        dialog.querySelector(".modal-close").focus();
      });
      overlay.addEventListener("click", function (event) {
        if (event.target === overlay || event.target.closest("[data-close]")) closeDialog(overlay);
      });
      overlay.addEventListener("keydown", function (event) {
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          closeDialog(overlay);
        }
        if (event.key !== "Tab") return;
        var controls = Array.from(dialog.querySelectorAll(
          "button:enabled, input:enabled, select:enabled, textarea:enabled"
        )).filter(function (control) {
          return control.tabIndex >= 0 && control.getClientRects().length > 0;
        });
        var first = controls[0], last = controls[controls.length - 1];
        if (first && event.target === (event.shiftKey ? first : last)) {
          event.preventDefault();
          (event.shiftKey ? last : first).focus();
        }
      });
    });
  }

  function clearErrors() {
    document.querySelectorAll(".tax-field-error").forEach(function (node) { node.remove(); });
    document.querySelectorAll(".tax-field-invalid").forEach(function (node) {
      node.classList.remove("tax-field-invalid");
      node.removeAttribute("aria-invalid");
    });
    var summary = document.getElementById("taxErrorSummary");
    if (summary) { summary.hidden = true; summary.innerHTML = ""; }
  }

  function showErrors(errors) {
    clearErrors();
    var summary = document.getElementById("taxErrorSummary");
    if (!summary || !errors.length) return;
    summary.hidden = false;
    summary.replaceChildren();
    var heading = document.createElement("strong");
    heading.textContent = t("tax-validation-summary-title", "Fix these fields before submitting");
    summary.appendChild(heading);
    var list = document.createElement("ul");
    errors.forEach(function (error) {
      var item = document.createElement("li");
      var button = document.createElement("button");
      button.type = "button";
      button.setAttribute("data-error-field", error.fieldId);
      button.textContent = error.label + ": " + error.message;
      button.addEventListener("click", function () { focusField(error.fieldId); });
      item.appendChild(button);
      list.appendChild(item);
    });
    summary.appendChild(list);
    errors.forEach(function (error) {
      var field = document.getElementById(error.fieldId);
      if (!field) return;
      field.classList.add("tax-field-invalid");
      field.setAttribute("aria-invalid", "true");
      var node = document.createElement("p");
      node.className = "tax-field-error";
      node.id = "tax-error-" + error.fieldId;
      node.setAttribute("role", "alert");
      node.textContent = error.message;
      var host = field.closest(".form-group") || field.parentNode;
      if (host) host.appendChild(node);
    });
    focusField(errors[0].fieldId);
  }

  function focusField(fieldId) {
    var field = document.getElementById(fieldId) || document.querySelector('[name="' + fieldId + '"]');
    if (!field) return;
    field.focus();
    if (typeof field.scrollIntoView === "function") field.scrollIntoView({ block: "nearest" });
  }

  function numberValue(id) {
    var node = document.getElementById(id);
    var value = node ? Number(node.value) : 0;
    return Number.isFinite(value) ? value : 0;
  }

  function textValue(id) {
    var node = document.getElementById(id);
    return node ? String(node.value || "").trim() : "";
  }

  // Read the visible label instead of the input id, so the summary names the
  // field the way the form does and still follows the current locale.
  function fieldLabel(fieldId) {
    var field = document.getElementById(fieldId);
    var group = field && typeof field.closest === "function" ? field.closest(".form-group") : null;
    var labelNode = group && typeof group.querySelector === "function" ? group.querySelector("label") : null;
    var text = labelNode ? String(labelNode.textContent || "").trim() : "";
    return text || fieldId;
  }

  function validate(tab) {
    var errors = [];
    function require(id, code) {
      if (!textValue(id)) errors.push({ fieldId: id, code: code, label: fieldLabel(id), message: t("tax-error-required", "Required") });
    }
    if (tab === "nfe") {
      require("nfeDestinatario", "required");
      var cfop = textValue("nfeCfop");
      if (!cfop) errors.push({ fieldId: "nfeCfop", code: "required", label: "CFOP", message: t("tax-error-required", "Required") });
      else if (!/^\d{4}$/.test(cfop)) errors.push({ fieldId: "nfeCfop", code: "format", label: "CFOP", message: t("tax-error-cfop-format", "Use four digits") });
      var products = document.querySelectorAll("#nfeProdutos .form-row");
      var validProduct = false;
      products.forEach(function (row) {
        var desc = row.querySelector(".produto-desc");
        var value = row.querySelector(".produto-valor");
        if (desc && value && desc.value.trim() && Number(value.value) > 0) validProduct = true;
      });
      if (!validProduct) {
        errors.push({ fieldId: "nfeProdutosDesc", code: "products", label: t("tax-products-label", "Products"), message: t("tax-error-products", "Add at least one product with a description and value") });
      }
    } else if (tab === "nfse") {
      require("nfseTomador", "required");
      require("nfseDescricao", "required");
      require("nfseCodigoServico", "required");
      if (numberValue("nfseValor") <= 0) {
        errors.push({ fieldId: "nfseValor", code: "amount", label: t("tax-value-label", "Value"), message: t("tax-error-amount", "Enter a value greater than zero") });
      }
    } else if (tab === "cte") {
      require("cteRemetente", "required");
      require("cteDestinatario", "required");
      require("cteOrigem", "required");
      require("cteDestino", "required");
      if (numberValue("ctePeso") <= 0) {
        errors.push({ fieldId: "ctePeso", code: "weight", label: t("tax-weight-label", "Weight"), message: t("tax-error-weight", "Enter a weight greater than zero") });
      }
    }
    return errors;
  }

  function setState(state, detail) {
    var node = document.getElementById("taxSubmitStatus");
    if (!node) return;
    var root = node.closest(".tax-app");
    var footer = root && root.querySelector(".modal-overlay.active .modal-footer");
    if (state && footer) footer.before(node);
    node.hidden = !state;
    node.dataset.state = state || "";
    if (!state) { node.innerHTML = ""; return; }
    var labels = {
      checking: t("tax-state-checking", "Checking the document"),
      submitting: t("tax-state-submitting", "Submitting the document"),
      pending: t("tax-state-pending", "Document pending authorization"),
      accepted: t("tax-state-accepted", "Document accepted"),
      rejected: t("tax-state-rejected", "Document rejected"),
      downloadable: t("tax-state-downloadable", "Document available for download")
    };
    var heading = document.createElement("strong");
    heading.textContent = labels[state] || state;
    node.replaceChildren(heading);
    if (detail) {
      var explanation = document.createElement("span");
      explanation.textContent = detail;
      node.appendChild(explanation);
    }
    return node;
  }

  async function reportCreation(response, issuedMessage, notify) {
    if (!response.ok) throw new Error("HTTP " + response.status);
    var documentRecord = await response.json().catch(function () { return null; });
    var status = documentRecord && documentRecord.id
      ? String(documentRecord.status || "").trim().toLowerCase() : "";
    if (["authorized", "autorizada", "autorizado"].includes(status)) {
      setState("accepted", issuedMessage);
      notify(issuedMessage);
      return;
    }
    if (["pending", "pendente", "aguardando", "processing", "processando"].includes(status)) {
      setState("pending");
      notify(t("tax-state-pending", "Document pending authorization"), "warning");
      return;
    }
    if (["rejected", "rejeitada", "refused", "denied", "cancelled", "canceled"].includes(status)) {
      throw new Error(t("tax-state-rejected", "Document rejected"));
    }
    throw new Error(t("tax-check-status", "Check status before resubmitting"));
  }

  function offerStatusCheck(onCheck) {
    var node = document.getElementById("taxSubmitStatus");
    if (!node) return;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "btn btn-secondary btn-sm";
    button.textContent = t("tax-check-status", "Check status before resubmitting");
    button.addEventListener("click", function () {
      if (typeof onCheck === "function") onCheck();
    });
    node.appendChild(button);
  }

  function snapshot(tab) {
    var data = {};
    (DRAFT_FIELDS[tab] || []).forEach(function (id) {
      var field = document.getElementById(id);
      if (field) data[id] = field.value;
    });
    var panel = document.getElementById("panel-" + tab);
    if (!panel) return data;
    panel.querySelectorAll("input, textarea, select").forEach(function (field) {
      if (field.id) data[field.id] = field.value;
    });
    if (tab === "nfe") {
      var rows = document.querySelectorAll("#nfeProdutos .form-row");
      if (rows.length) {
        data.__products = Array.prototype.map.call(rows, function (row) {
          return [row.querySelector(".produto-desc") ? row.querySelector(".produto-desc").value : "",
            row.querySelector(".produto-valor") ? row.querySelector(".produto-valor").value : ""];
        });
      }
    }
    return data;
  }

  function appendProductRow(container) {
    var row = document.createElement("div");
    row.className = "form-row";
    var suffix = container.children.length ? "-" + (container.children.length + 1) : "";
    function addField(id, className, type, labelKey, fallback, placeholder) {
      var group = document.createElement("div");
      group.className = "form-group";
      var label = document.createElement("label");
      label.htmlFor = id + suffix;
      label.dataset.i18n = labelKey;
      label.textContent = t(labelKey, fallback);
      var input = document.createElement("input");
      input.id = label.htmlFor;
      input.type = type;
      input.className = className;
      input.dataset.i18nPlaceholder = placeholder;
      group.append(label, input);
      row.appendChild(group);
    }
    addField("nfeProdutosDesc", "produto-desc", "text", "tax-product-description", "Product description", "tax-placeholder-description");
    addField("nfeProdutosValor", "produto-valor", "number", "tax-product-amount", "Product amount", "tax-placeholder-value-brl");
    container.appendChild(row);
    if (window.i18n && window.i18n.translatePage) window.i18n.translatePage(row);
    if (window.GBFormFields) window.GBFormFields.scan(row);
    return row;
  }

  function restore(tab, data) {
    if (!data) return;
    var ids = (DRAFT_FIELDS[tab] || []).slice();
    var panel = document.getElementById("panel-" + tab);
    if (panel) {
      panel.querySelectorAll("input, textarea, select").forEach(function (field) {
        if (field.id) ids.push(field.id);
      });
    }
    ids.forEach(function (id) {
      if (!Object.prototype.hasOwnProperty.call(data, id)) return;
      var field = document.getElementById(id);
      if (field) field.value = data[id];
    });
    if (tab !== "nfe" || !Array.isArray(data.__products)) return;
    var container = document.getElementById("nfeProdutos");
    if (!container) return;
    while (container.children.length > data.__products.length) container.removeChild(container.lastChild);
    data.__products.forEach(function (pair, index) {
      var row = container.children[index] || appendProductRow(container);
      var desc = row.querySelector(".produto-desc");
      var value = row.querySelector(".produto-valor");
      if (desc) desc.value = pair[0] || "";
      if (value) value.value = pair[1] || "";
    });
  }

  function syncTabs(active) {
    var strip = active.parentElement;
    strip.querySelectorAll(".tab").forEach(function (tab) {
      tab.setAttribute("aria-selected", String(tab === active));
      tab.tabIndex = tab === active ? 0 : -1;
    });
    var frame = strip.getBoundingClientRect();
    var item = active.getBoundingClientRect();
    if (item.left < frame.left) strip.scrollLeft += item.left - frame.left - 4;
    else if (item.right > frame.right) strip.scrollLeft += item.right - frame.right + 4;
  }

  function navigateTabs(event) {
    var tab = event.currentTarget;
    var tabs = Array.from(tab.parentElement.querySelectorAll(".tab"));
    var index = tabs.indexOf(tab);
    if (event.key === "ArrowRight") index = (index + 1) % tabs.length;
    else if (event.key === "ArrowLeft") index = (index + tabs.length - 1) % tabs.length;
    else if (event.key === "Home") index = 0;
    else if (event.key === "End") index = tabs.length - 1;
    else return;
    event.preventDefault();
    tabs[index].click();
    tabs[index].focus({ preventScroll: true });
  }

  function activate(tab, onChange) {
    var docType = document.getElementById("taxDocType");
    var periodNode = document.getElementById("taxPeriod");
    if (docType) docType.textContent = label(tab);
    if (periodNode) periodNode.textContent = period();
    var assistant = window.__taxAssistant;
    if (assistant) assistant.update({ context: label(tab) + " · " + period() });
    if (typeof onChange === "function") onChange(tab);
  }

  function spedUnavailableReason() {
    return t("tax-sped-readonly-reason",
      "This server only lists SPED periods (GET /api/tax/sped); it has no route to generate or download the file.");
  }

  function spedNoPeriods() {
    return t("tax-sped-no-periods",
      "No SPED period recorded — this server cannot generate the file.");
  }

  function spedRequestError(status) {
    if (status === 401 || status === 403) {
      return t("tax-sped-auth-error",
        "SPED records unavailable: sign in with permission to read tax data (HTTP {status}).",
        { status: String(status) });
    }
    return t("tax-sped-endpoint-error",
      "SPED records unavailable: the server has no working SPED list route (HTTP {status}).",
      { status: String(status) });
  }

  function guard(tab) {
    var errors = validate(tab);
    if (!errors.length) { clearErrors(); return true; }
    showErrors(errors);
    setState("");
    return false;
  }

  function mountAssistant(host) {
    if (!window.GBEntityChat || !host) return null;
    return window.GBEntityChat.attach(host, {
      entity: { type: "app", id: "tax", name: t("tax-document-type", "Document type") },
      context: label("nfe") + " · " + period(),
      question: t("tax-assistant-question", "Explain this validation category")
    });
  }

  window.GBTaxValidation = {
    bindDialogs: bindDialogs,
    syncTabs: syncTabs,
    navigateTabs: navigateTabs,
    closeDialog: closeDialog,
    label: label,
    period: period,
    validate: validate,
    guard: guard,
    showErrors: showErrors,
    clearErrors: clearErrors,
    setState: setState,
    spedUnavailableReason: spedUnavailableReason,
    spedNoPeriods: spedNoPeriods,
    spedRequestError: spedRequestError,
    offerStatusCheck: offerStatusCheck,
    reportCreation: reportCreation,
    snapshot: snapshot,
    appendProductRow: appendProductRow,
    restore: restore,
    activate: activate,
    mountAssistant: mountAssistant
  };
})(window);

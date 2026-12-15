"use strict";

/*
 * #3720 — the visible Docs AI destination and consent notice.
 *
 * The form server-renders the endpoint it will really call and the document
 * classification. This module presents those values, requires an explicit
 * consent, and blocks the request when the destination is disallowed for the
 * classification or cannot be confirmed. The policy lives in
 * `04d_ai_destination_policy.js`.
 */
(function (window, document) {
  var P = window.DocsAiDestination;
  if (!P) return;
  var FORM_SELECTOR = "form[data-docs-ai-form]";
  var SUBMIT_SELECTOR = "[data-docs-ai-submit]";
  var NOTICE_ATTR = "data-docs-ai-destination-notice";
  var STATE_ATTR = "data-docs-ai-destination-state";
  var CONSENT_ATTR = "data-docs-ai-consent";
  var FORM_PATH = "/suite/docs/forms/ai";
  var AI_PREFIX = "/api/docs/ai";

  function make(container, tag, className, text) {
    var doc = (container && container.ownerDocument) || document;
    var node = doc.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  function ensureNotice(form) {
    var bound = form.__docsAiDestination;
    if (bound && bound.notice && bound.notice.parentNode === form) return bound;
    if (!form.querySelector || !form.appendChild) return null;
    var previous = form.querySelector("[" + NOTICE_ATTR + "]");
    if (previous && previous.parentNode) previous.parentNode.removeChild(previous);
    var notice = make(form, "div", "docs-ai-destination");
    notice.setAttribute(NOTICE_ATTR, "true");
    notice.setAttribute("role", "group");
    notice.setAttribute("aria-label", P.t("docs-ai-destination-title", "AI processing destination"));

    function row(labelKey, labelFallback, valueAttr) {
      var line = make(form, "p", "docs-ai-destination-row");
      var value = make(form, "span");
      value.setAttribute(valueAttr, "true");
      line.appendChild(make(form, "strong", "", P.t(labelKey, labelFallback) + ": "));
      line.appendChild(value);
      notice.appendChild(line);
      return value;
    }

    var title = make(form, "p", "docs-ai-destination-title",
      P.t("docs-ai-destination-title", "AI processing destination"));
    var scope = row("docs-ai-destination-scope", "Destination", "data-docs-ai-destination-value");
    var provider = row("docs-ai-destination-provider", "Provider", "data-docs-ai-destination-provider");
    var region = row("docs-ai-destination-region", "Region", "data-docs-ai-destination-region");
    var classification = row("docs-ai-destination-classification", "Classification",
      "data-docs-ai-destination-classification");
    var selection = row("docs-ai-destination-scope-label", "Selection",
      "data-docs-ai-destination-selection");

    var status = make(form, "p", "docs-ai-destination-status");
    status.setAttribute("data-docs-ai-destination-status", "true");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");

    var consent = make(form, "label", "docs-ai-destination-consent");
    var checkbox = make(form, "input");
    checkbox.type = "checkbox";
    checkbox.setAttribute(CONSENT_ATTR, "true");
    var consentText = make(form, "span", "docs-ai-destination-consent-text");
    consentText.setAttribute("data-docs-ai-destination-consent-text", "true");
    consent.appendChild(checkbox);
    consent.appendChild(consentText);

    notice.insertBefore(title, notice.firstChild);
    notice.appendChild(status);
    notice.appendChild(consent);

    var submit = form.querySelector(SUBMIT_SELECTOR);
    if (submit && submit.parentNode === form) form.insertBefore(notice, submit);
    else form.appendChild(notice);

    form.__docsAiDestination = {
      notice: notice,
      scope: scope,
      provider: provider,
      region: region,
      classification: classification,
      selection: selection,
      status: status,
      consent: checkbox,
      consentText: consentText
    };
    return form.__docsAiDestination;
  }

  function render(form) {
    var parts = ensureNotice(form);
    if (!parts) return P.decide(P.destinationFor(form), P.classificationFor(form));
    var decision = P.decide(P.destinationFor(form), P.classificationFor(form));
    var consent = parts.consent;
    var source = form.querySelector ? form.querySelector("textarea[data-docs-ai-source]") : null;
    var currentText = source ? String(source.value || "") : "";
    if (parts.lastSource !== undefined && parts.lastSource !== currentText) consent.checked = false;
    parts.lastSource = currentText;
    if (!decision.allowed) consent.checked = false;
    parts.notice.setAttribute(STATE_ATTR, decision.state);
    parts.scope.textContent = P.destinationLabel(decision.destination);
    parts.provider.textContent = decision.destination.provider
      || decision.destination.model
      || P.t("docs-ai-destination-provider-unknown", "not reported");
    parts.region.textContent = P.regionLabel(decision.destination);
    parts.classification.textContent = P.levelLabel(decision.level);
    parts.selection.textContent = P.selectionLabel(form);
    parts.status.textContent = P.statusFor(decision);
    parts.consentText.textContent = decision.allowed ? P.consentLabel(decision)
      : P.t("docs-ai-destination-no-consent", "Sending is blocked for this destination.");
    consent.disabled = !decision.allowed;
    var submit = form.querySelector ? form.querySelector(SUBMIT_SELECTOR) : null;
    if (submit) submit.disabled = !decision.allowed || !consent.checked;
    return decision;
  }

  function mount(form) {
    if (!form || form.__docsAiDestinationBound) return;
    form.__docsAiDestinationBound = true;
    form.addEventListener("change", function () { render(form); });
    form.addEventListener("input", function () { render(form); });
    render(form);
  }

  function scan(root) {
    var scope = root && root.querySelectorAll ? root : document;
    var forms = scope.querySelectorAll ? scope.querySelectorAll(FORM_SELECTOR) : [];
    for (var i = 0; i < forms.length; i += 1) mount(forms[i]);
  }

  function pathOf(detail) {
    if (!detail) return "";
    if (typeof detail.path === "string" && detail.path) return detail.path;
    if (detail.pathInfo && detail.pathInfo.requestPath) return detail.pathInfo.requestPath;
    return "";
  }

  function formOf(detail) {
    var elt = detail && detail.elt;
    if (elt && elt.tagName === "FORM" && elt.hasAttribute && elt.hasAttribute("data-docs-ai-form")) {
      return elt;
    }
    if (elt && elt.closest) {
      var own = elt.closest(FORM_SELECTOR);
      if (own) return own;
    }
    var target = detail && detail.target;
    return target && target.closest ? target.closest(FORM_SELECTOR) : null;
  }

  function documentId(form, body) {
    var hidden = form.querySelector ? form.querySelector("input[name='document_id']") : null;
    return String((body && (body.document_id || body.doc_id || body.id))
      || (hidden && hidden.value) || "");
  }

  function authorize(body) {
    var form = document.querySelector ? document.querySelector(FORM_SELECTOR) : null;
    if (!form) {
      return {
        allowed: false,
        message: P.t("docs-ai-destination-unknown",
          "The AI destination could not be confirmed, so the selected text will not be sent.")
      };
    }
    var decision = P.decide(P.destinationFor(form), P.classificationFor(form));
    if (!decision.allowed) {
      return { allowed: false, message: P.statusFor(decision), decision: decision };
    }
    var key = P.grantKey(decision.destination, decision.level, documentId(form, body));
    if (!P.hasGrant(key)) {
      return {
        allowed: false,
        message: P.t("docs-ai-destination-consent-required",
          "Accept the destination notice before sending the selected text."),
        decision: decision
      };
    }
    return { allowed: true, decision: decision };
  }

  function onConfigRequest(event) {
    var detail = event && event.detail || {};
    var path = pathOf(detail);
    if (path === FORM_PATH) {
      var declared = P.declaredClassification();
      if (declared && detail.parameters) detail.parameters.classification = declared;
      return;
    }
    if (path.indexOf(AI_PREFIX) !== 0) return;
    var form = formOf(detail);
    if (!form) return;
    var decision = render(form);
    var parts = form.__docsAiDestination;
    if (!decision.allowed) {
      if (event.preventDefault) event.preventDefault();
      return;
    }
    if (!parts || !parts.consent.checked) {
      if (event.preventDefault) event.preventDefault();
      if (parts && parts.status) {
        parts.status.textContent = P.t("docs-ai-destination-consent-required",
          "Accept the destination notice before sending the selected text.");
      }
      if (parts && parts.consent.focus) parts.consent.focus();
      return;
    }
    P.grant(decision.destination, decision.level, documentId(form, null));
    if (detail.parameters) {
      detail.parameters.classification = decision.level;
      detail.parameters.destination_scope = decision.destination.scope;
      detail.parameters.destination_host = decision.destination.host;
    }
    if (parts.status) {
      parts.status.textContent = P.t("docs-ai-destination-sending",
        "Sending { $count } characters to { $destination }.",
        {
          count: P.selectionInfo(form).count,
          destination: P.destinationLabel(decision.destination)
        });
    }
  }

  function onAfterSwap(event) {
    var detail = event && event.detail || {};
    scan(detail.target || detail.elt || document);
  }

  document.addEventListener("click", function (event) {
    var action = event && event.target && event.target.closest
      ? event.target.closest("[data-docs-ai-action]")
      : null;
    if (!action || !action.closest) return;
    var form = action.closest(FORM_SELECTOR);
    if (form) render(form);
  });
  document.addEventListener("htmx:configRequest", onConfigRequest);
  document.addEventListener("htmx:afterSwap", onAfterSwap);
  scan(document);

  P.render = render;
  P.mount = mount;
  P.authorize = authorize;
  window.DocsAiDestinationNotice = { render: render, mount: mount, authorize: authorize };
})(window, document);

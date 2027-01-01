/* #4236 — Private Cloud deployment actions: transitions, resume, retry, cleanup. */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.GBPrivateCloudDeployments = factory();
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  function renderDeployments(deployments, t, esc, D) {
    if (!deployments || !deployments.length) {
      return '<p data-private-cloud-empty>' + esc(t("cloud-private-cloud-no-deployments", "No Private Cloud deployments in this workspace.")) + '</p>';
    }
    var readinessFn = D && typeof D.deploymentReadiness === "function"
      ? D.deploymentReadiness
      : function (row) { return { status: row.status }; };
    var actionFn = D && typeof D.deploymentActions === "function"
      ? D.deploymentActions
      : function () { return []; };
    return '<ul>' + deployments.map(function (row) {
      var readiness = readinessFn(row);
      var actions = actionFn(row);
      var id = String(row.id || "");
      var hasPayment = actions.some(function (a) { return a.requiresPayment; });
      var hasValidation = actions.some(function (a) { return a.requiresValidation; });
      var hasCleanup = actions.some(function (a) { return a.requiresCleanup; });
      var actionHtml = actions.length
        ? '<div class="pc-deployment-actions" data-deployment-actions="1">' +
          '<h3>' + esc(t("cloud-private-cloud-deployment-actions", "Deployment actions")) + '</h3>' +
          '<label class="pc-deployment-note">' + esc(t("cloud-private-cloud-note-label", "Note (optional)")) +
          '<input type="text" maxlength="500" data-deployment-note autocomplete="off"></label>' +
          (hasPayment
            ? '<label class="pc-check"><input type="checkbox" data-deployment-payment> <span>' +
              esc(t("cloud-private-cloud-payment-received", "Payment received and approved")) + '</span></label>'
            : "") +
          (hasValidation
            ? '<fieldset data-deployment-validation><legend>' + esc(t("cloud-private-cloud-validation-legend", "Validation checks")) + '</legend>' +
              '<label class="pc-check"><input type="checkbox" data-validation-health> <span>' +
              esc(t("cloud-private-cloud-validation-health", "Health check passed")) + '</span></label>' +
              '<label class="pc-check"><input type="checkbox" data-validation-ownership> <span>' +
              esc(t("cloud-private-cloud-validation-ownership", "Ownership check passed")) + '</span></label>' +
              '<label class="pc-check"><input type="checkbox" data-validation-routing> <span>' +
              esc(t("cloud-private-cloud-validation-routing", "Routing check passed")) + '</span></label></fieldset>'
            : "") +
          (hasCleanup
            ? '<fieldset data-deployment-cleanup><legend>' + esc(t("cloud-private-cloud-cleanup-legend", "Cleanup confirmation")) + '</legend>' +
              '<label class="pc-check"><input type="checkbox" data-cleanup-owned> <span>' +
              esc(t("cloud-private-cloud-cleanup-owned", "Resource is owned by the seller")) + '</span></label>' +
              '<label class="pc-check"><input type="checkbox" data-cleanup-unused> <span>' +
              esc(t("cloud-private-cloud-cleanup-unused", "Resource is unused")) + '</span></label>' +
              '<label class="pc-check"><input type="checkbox" data-cleanup-approval> <span>' +
              esc(t("cloud-private-cloud-cleanup-approval", "Explicit cleanup approval granted")) + '</span></label></fieldset>'
            : "") +
          '<div class="pc-deployment-buttons">' + actions.map(function (action) {
            return '<button type="button" class="btn btn-outline btn-sm" data-deployment-action="' +
              esc(action.action) + '" data-deployment-id="' + esc(id) + '">' +
              esc(t(action.labelKey, action.fallback)) + '</button>';
          }).join("") + '</div></div>'
        : '<p class="pc-next">' + esc(t("cloud-private-cloud-no-actions", "No actions available.")) + '</p>';
      return '<li data-private-cloud-deployment="' + esc(id) + '" data-deployment-status="' + esc(readiness.status || "") + '">' +
        '<strong>' + esc(row.offer_id || "") + '</strong> · ' + esc(row.provider || "") +
        ' · ' + esc(readiness.status || "") +
        '<span class="pc-readiness">' +
        esc(t("cloud-private-cloud-infrastructure-ready", "Infrastructure ready")) + ': ' +
        esc(readiness.infrastructureReady ? t("cloud-migrations-yes", "Yes") : t("cloud-migrations-no", "No")) +
        ' · ' + esc(t("cloud-private-cloud-workspace-ready", "Workspace ready")) + ': ' +
        esc(readiness.workspaceReady ? t("cloud-migrations-yes", "Yes") : t("cloud-migrations-no", "No")) +
        '</span>' +
        (readiness.missingPrerequisites && readiness.missingPrerequisites.length
          ? '<span class="pc-prereq">' + esc(t("cloud-private-cloud-prereq", "Missing prerequisite")) + ': ' +
            esc(readiness.missingPrerequisites.join("; ")) + '</span>'
          : "") +
        '<span class="pc-next">' + esc(t(readiness.nextStepKey || "cloud-private-cloud-next-pending", "")) + '</span>' +
        actionHtml + '</li>';
    }).join("") + '</ul>';
  }

  function errorKeyFor(code) {
    if (code === "payment_required") return ["cloud-private-cloud-payment-required", "Confirm the payment gate before starting provisioning."];
    if (code === "validation_required") return ["cloud-private-cloud-validation-required", "Complete all validation checks before marking the deployment ready."];
    if (code === "cleanup_required") return ["cloud-private-cloud-cleanup-required", "Confirm ownership, unused status and approval before cleanup."];
    return ["cloud-private-cloud-order-invalid", "Complete the order prerequisites before continuing."];
  }

  function bindDeploymentActions(options) {
    var rootNode = options.rootNode;
    if (!rootNode || rootNode.getAttribute("data-deployment-actions-bound") === "1") return;
    rootNode.setAttribute("data-deployment-actions-bound", "1");
    var state = options.state;
    var D = options.delivery;
    var t = options.t;
    var apiFetch = options.apiFetch;
    var setStatus = options.setStatus;
    var loadOrgData = options.loadOrgData;

    function setButtonsDisabled(disabled) {
      Array.prototype.forEach.call(rootNode.querySelectorAll("[data-deployment-action]"), function (button) {
        button.disabled = !!disabled;
      });
    }

    rootNode.addEventListener("click", function (event) {
      var button = event.target && event.target.closest ? event.target.closest("[data-deployment-action]") : null;
      if (!button || state.deploymentsBusy) return;
      var action = button.getAttribute("data-deployment-action");
      var deploymentId = button.getAttribute("data-deployment-id");
      var item = button.closest("[data-private-cloud-deployment]");
      if (!deploymentId || !action || !item) return;
      function checked(selector) {
        var input = item.querySelector(selector);
        return Boolean(input && input.checked);
      }
      var noteInput = item.querySelector("[data-deployment-note]");
      var built = D.buildTransitionPayload(action, {
        note: noteInput ? noteInput.value : "",
        payment_received: checked("[data-deployment-payment]"),
        health_ok: checked("[data-validation-health]"),
        ownership_ok: checked("[data-validation-ownership]"),
        routing_ok: checked("[data-validation-routing]"),
        owned_by_seller: checked("[data-cleanup-owned]"),
        unused: checked("[data-cleanup-unused]"),
        approval_granted: checked("[data-cleanup-approval]")
      });
      if (!built.ok) {
        var spec = errorKeyFor(built.errors[0]);
        setStatus(t(spec[0], spec[1]), true);
        return;
      }
      state.deploymentsBusy = true;
      setButtonsDisabled(true);
      setStatus(t("cloud-private-cloud-transition-running", "Applying deployment action…"), false);
      var endpoint = typeof options.transitionEndpoint === "function"
        ? options.transitionEndpoint(deploymentId)
        : D.transitionEndpoint(state.orgId, deploymentId);
      apiFetch(endpoint, { method: "POST", body: JSON.stringify(built.payload) })
        .then(function (result) {
          if (!result.ok) {
            var detail = result.data && (result.data.message || result.data.error || result.data.detail);
            throw new Error(detail || "transition");
          }
          setStatus(t("cloud-private-cloud-transition-done", "Deployment updated."), false);
          return loadOrgData();
        })
        .catch(function (error) {
          setStatus(t("cloud-private-cloud-transition-error", "Could not update the deployment.") +
            (error && error.message ? " " + error.message : ""), true);
          return Promise.resolve(loadOrgData()).catch(function () { return null; });
        })
        .finally(function () {
          state.deploymentsBusy = false;
          setButtonsDisabled(false);
        });
    });
  }

  return {
    renderDeployments: renderDeployments,
    bindDeploymentActions: bindDeploymentActions
  };
});

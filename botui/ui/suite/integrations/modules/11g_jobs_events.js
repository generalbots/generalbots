"use strict";

/* Jobs tab — one listener set for the whole panel (#3145).
   The list, the detail, the two pickers and the form are rendered from state,
   so wiring is one delegated handler per event type. */

(function (namespace) {
    function panel(root) {
        return root.querySelector('[data-panel="jobs"]');
    }

    function form(root) {
        return namespace.jobsForm(root);
    }

    function handleAction(root, action) {
        if (action === "refresh-jobs") {
            namespace.jobsRefresh(root);
        } else if (action === "new-job") {
            namespace.jobsFormToggle(root, null);
        } else if (action === "cancel-job") {
            namespace.jobsFormReset(root);
        } else if (action === "jobs-close-detail") {
            namespace.jobsCloseDetail(root);
        } else if (action === "jobs-rerun") {
            namespace.jobsRerun(root);
        } else if (action === "jobs-conflict-replace") {
            namespace.jobsReplaceConflict(root);
        } else if (action === "jobs-conflict-keep") {
            namespace.jobsKeepConflict(root);
        } else if (action === "jobs-reconnect") {
            namespace.jobsReconnect(root);
        } else if (action === "jobs-pause") {
            namespace.jobsControl(root, "pause");
        } else if (action === "jobs-resume") {
            namespace.jobsControl(root, "resume");
        } else if (action === "jobs-cancel") {
            namespace.jobsControl(root, "cancel");
        } else if (action === "jobs-retry") {
            namespace.jobsControl(root, "retry");
        } else if (action === "jobs-schedule") {
            namespace.jobsSchedule(root);
        } else if (action === "jobs-toggle-dead-letter") {
            namespace.jobsToggleDeadLetter(root);
        } else if (action === "jobs-audit") {
            namespace.jobsLoadAudit(root);
        } else if (action === "jobs-reconcile-verify") {
            namespace.jobsReconcileVerify(root);
        } else if (action === "jobs-open-files") {
            namespace.jobsOpenFiles(root);
        }
    }

    function handlePickerClick(root, target) {
        var node = target.closest("[data-jobs-picker]");
        if (!node) {
            return false;
        }
        var which = node.getAttribute("data-jobs-picker");
        if (node.hasAttribute("data-jobs-picker-crumb")) {
            namespace.jobsPickerCrumb(root, which, node.getAttribute("data-jobs-picker-crumb"));
            return true;
        }
        if (node.hasAttribute("data-jobs-picker-enter")) {
            namespace.jobsPickerEnter(
                root,
                which,
                node.getAttribute("data-jobs-picker-enter"),
                node.getAttribute("data-jobs-picker-label")
            );
            return true;
        }
        if (node.hasAttribute("data-jobs-picker-file")) {
            namespace.jobsPickerEnter(
                root,
                which,
                node.getAttribute("data-jobs-picker-file"),
                node.getAttribute("data-jobs-picker-label")
            );
            return true;
        }
        return false;
    }

    function handleClick(root, event) {
        if (handlePickerClick(root, event.target)) {
            return;
        }
        var reconcileOpen = event.target.closest("[data-jobs-reconcile-key]");
        if (reconcileOpen) {
            namespace.jobsReconcileOpen(root, reconcileOpen.getAttribute("data-jobs-reconcile-key"));
            return;
        }
        if (event.target.closest("[data-jobs-reconcile-back]")) {
            namespace.jobsReconcileBack(root);
            return;
        }
        var opener = event.target.closest("[data-jobs-open]");
        if (opener) {
            namespace.jobsOpenDetail(root, opener.getAttribute("data-jobs-open"));
            return;
        }
        var actionButton = event.target.closest("[data-action]");
        if (actionButton) {
            handleAction(root, actionButton.getAttribute("data-action"));
        }
    }

    function handleChange(root, event) {
        var target = event.target;
        var jobs = namespace.jobsState(root);
        var current = form(root);
        if (target.matches("[data-jobs-mode]") && current) {
            namespace.jobsFormMode(root, target.value);
            return;
        }
        if (target.matches("[data-jobs-provider]") && current) {
            namespace.jobsFormProviderChange(root, target.value, false);
            return;
        }
        if (target.matches("[data-jobs-bucket]") && current) {
            current.bucket = target.value;
            current.key = "";
            current.keyLabel = "";
            current.autoKey = false;
            namespace.jobsPickerLoad(root, "files", "");
            namespace.jobsRenderForm(root);
            return;
        }
        if (target.matches("[data-jobs-site]") && current) {
            namespace.jobsFormSelectSite(root, target.value);
            return;
        }
        if (target.matches("[data-jobs-list]") && current) {
            namespace.jobsFormSelectList(root, target.value);
            return;
        }
        if (target.matches("[data-jobs-policy]") && current) {
            current.policy = target.value;
            return;
        }
        if (target.matches("[data-jobs-dry-run]") && current) {
            current.dryRun = target.checked;
            return;
        }
        if (target.matches("[data-jobs-map-toggle]") && current) {
            var name = target.getAttribute("data-jobs-map-toggle");
            if (current.mapping[name]) {
                current.mapping[name].selected = target.checked;
            }
            return;
        }
        if (target.matches("[data-jobs-filter-direction]") && jobs) {
            jobs.filterDirection = target.value;
            namespace.jobsRenderList(root);
            return;
        }
        if (target.matches("[data-jobs-filter-status]") && jobs) {
            jobs.filterStatus = target.value;
            namespace.jobsRenderList(root);
        }
        if (target.matches("[data-jobs-reconcile-filter]") && jobs) {
            namespace.jobsReconcileFilter(root, target.value);
        }
    }

    function handleInput(root, event) {
        var target = event.target;
        var current = form(root);
        if (target.matches("[data-jobs-search]")) {
            var jobs = namespace.jobsState(root);
            if (jobs) {
                jobs.query = target.value.trim();
                namespace.jobsRenderList(root);
            }
            return;
        }
        if (!current) {
            return;
        }
        if (target.matches("[data-jobs-key]")) {
            current.key = target.value;
            current.autoKey = false;
            return;
        }
        if (target.matches("[data-jobs-name]")) {
            current.name = target.value;
            return;
        }
        if (target.matches("[data-jobs-schedule]")) {
            current.schedule = target.value;
            return;
        }
        if (target.matches("[data-jobs-map-header]")) {
            var name = target.getAttribute("data-jobs-map-header");
            if (current.mapping[name]) {
                current.mapping[name].header = target.value;
            }
        }
    }

    function handleSubmit(root, event) {
        if (event.target.matches("[data-jobs-new]")) {
            event.preventDefault();
            namespace.jobsFormSubmit(root);
        }
    }

    namespace.installJobsEvents = function (root) {
        var target = panel(root);
        if (!target || target.dataset.jobsEvents === "true") {
            return;
        }
        target.dataset.jobsEvents = "true";
        target.addEventListener("click", function (event) { handleClick(root, event); });
        target.addEventListener("change", function (event) { handleChange(root, event); });
        target.addEventListener("input", function (event) { handleInput(root, event); });
        target.addEventListener("submit", function (event) { handleSubmit(root, event); });
        var jobs = namespace.jobsState(root);
        if (jobs) {
            jobs.installed = true;
        }
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});

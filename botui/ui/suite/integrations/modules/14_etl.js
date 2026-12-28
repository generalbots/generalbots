"use strict";

/* Connectors and ETL jobs panel (#4746). Workspace-scoped JSON routes under
 * /api/user/integrations/*; every request carries the resolved bot id from the
 * app context so the backend can enforce branch/bot scope. */

(function (namespace) {
    var CONNECTOR_BASE = "/api/user/integrations/connectors";
    var ETL_BASE = "/api/user/integrations/etl";

    function t(key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        if (params && typeof params === "object" && typeof text === "string") {
            return text.replace(/\{\s*\$?\s*([^{}]+?)\s*\}/g, function (token, name) {
                return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
            });
        }
        return text;
    }

    function etlState(root) {
        var state = namespace.getState(root);
        if (!state) return null;
        state.etl = state.etl || {
            connectorsStatus: "idle",
            jobsStatus: "idle",
            connectors: [],
            jobs: [],
            busy: {}
        };
        return state.etl;
    }

    function botId() {
        return namespace.text(namespace.context && namespace.context.botId, "");
    }

    function withBot(url) {
        var id = botId();
        return id ? url + (url.indexOf("?") === -1 ? "?" : "&") + "bot_id=" + encodeURIComponent(id) : url;
    }

    function formatTime(value) {
        if (!value) return t("integrations-never", "never");
        var date = new Date(value);
        if (Number.isNaN(date.getTime())) return String(value);
        try {
            return new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" }).format(date);
        } catch (error) {
            return String(value);
        }
    }

    function badge(status) {
        var key = String(status || "").toLowerCase();
        var tone = ["ok", "success", "completed", "active"].indexOf(key) !== -1 ? " is-healthy"
            : (["failed", "error"].indexOf(key) !== -1 ? " is-error" : " is-warning");
        return '<span class="integrations-health-badge' + tone + '">' +
            namespace.escapeHtml(namespace.titleCase(status || "pending", "Pending")) + '</span>';
    }

    function setError(root, selector, message) {
        var node = root.querySelector(selector);
        if (!node) return;
        node.textContent = message || "";
        node.hidden = !message;
    }

    function renderConnectors(root) {
        var etl = etlState(root);
        if (!etl) return;
        var status = root.querySelector("[data-connector-status]");
        var list = root.querySelector("[data-connector-list]");
        if (!list) return;
        if (status) status.textContent = etl.connectors.length
            ? t("integrations-connectors-count", "{ $count } connectors", { count: etl.connectors.length })
            : t("integrations-connectors-empty", "No connectors yet.");
        list.setAttribute("aria-busy", "false");
        populateJobSelects(root, etl.connectors);
        if (!etl.connectors.length) {
            list.innerHTML = '<div class="integrations-access-empty">' +
                namespace.escapeHtml(t("integrations-connectors-empty", "No connectors yet.")) + '</div>';
            return;
        }
        list.innerHTML = etl.connectors.map(function (connector) {
            var lastTest = connector.last_test_status
                ? t("integrations-connectors-last-test", "Last test: { $value }", {
                    value: namespace.titleCase(connector.last_test_status) + " · " + formatTime(connector.last_test_at)
                })
                : t("integrations-connectors-last-test", "Last test: { $value }", { value: t("integrations-never", "never") });
            var lastSync = connector.last_sync_status
                ? t("integrations-connectors-last-sync", "Last sync: { $value }", {
                    value: namespace.titleCase(connector.last_sync_status) + " · " + formatTime(connector.last_sync_at)
                })
                : t("integrations-connectors-last-sync", "Last sync: { $value }", { value: t("integrations-never", "never") });
            var preview = connector.sample_row
                ? '<code>' + namespace.escapeHtml(JSON.stringify(connector.sample_row)) + '</code>' : "";
            return '<article class="integrations-access-card" data-connector-id="' + namespace.escapeHtml(connector.id) + '">' +
                '<div class="integrations-access-card-head"><span class="integrations-access-card-title">' +
                namespace.escapeHtml(connector.name) + '</span>' +
                (connector.active === false ? namespace.escapeHtml(t("integrations-access-disabled", "Disabled")) : badge(connector.last_test_status || "pending")) + '</div>' +
                '<div class="integrations-access-card-meta">' + namespace.escapeHtml(String(connector.connector_type || connector.type || "")) +
                (connector.description ? " · " + namespace.escapeHtml(connector.description) : "") + '</div>' + preview +
                '<div class="integrations-access-card-meta">' + namespace.escapeHtml(lastTest + " · " + lastSync +
                    " · " + t("integrations-connectors-schedule-value", "Schedule: { $value }", { value: connector.schedule || "manual" })) + '</div>' +
                '<div class="integrations-access-card-actions">' +
                '<button class="integrations-button integrations-button-subtle" type="button" data-action="etl-connector-test" data-connector-id="' + namespace.escapeHtml(connector.id) + '">' +
                namespace.escapeHtml(t("integrations-connectors-test", "Test")) + '</button>' +
                '<button class="integrations-button integrations-button-subtle" type="button" data-action="etl-connector-sync" data-connector-id="' + namespace.escapeHtml(connector.id) + '">' +
                namespace.escapeHtml(t("integrations-connectors-sync", "Sync")) + '</button></div></article>';
        }).join("");
    }

    function populateJobSelects(root, connectors) {
        ["[data-etl-source]", "[data-etl-destination]"].forEach(function (selector) {
            var select = root.querySelector(selector);
            if (!select) return;
            var current = select.value;
            var placeholder = selector === "[data-etl-source]"
                ? t("integrations-etl-jobs-source-placeholder", "Select a source connector")
                : t("integrations-etl-jobs-destination-placeholder", "Select a destination connector");
            select.innerHTML = '<option value="">' + namespace.escapeHtml(placeholder) + '</option>' +
                connectors.map(function (connector) {
                    return '<option value="' + namespace.escapeHtml(connector.id) + '">' +
                        namespace.escapeHtml(connector.name + " (" + (connector.connector_type || connector.type || "connector") + ")") + '</option>';
                }).join("");
            if (current && connectors.some(function (connector) { return connector.id === current; })) {
                select.value = current;
            }
        });
    }

    function renderJobs(root) {
        var etl = etlState(root);
        if (!etl) return;
        var status = root.querySelector("[data-etl-status]");
        var list = root.querySelector("[data-etl-list]");
        if (!list) return;
        if (status) status.textContent = etl.jobs.length
            ? t("integrations-etl-jobs-count", "{ $count } ETL jobs", { count: etl.jobs.length })
            : t("integrations-etl-jobs-empty", "No ETL jobs yet.");
        list.setAttribute("aria-busy", "false");
        if (!etl.jobs.length) {
            list.innerHTML = '<div class="integrations-access-empty">' +
                namespace.escapeHtml(t("integrations-etl-jobs-empty", "No ETL jobs yet.")) + '</div>';
            return;
        }
        list.innerHTML = etl.jobs.map(function (job) {
            var lastRun = job.last_run_at || job.last_run
                ? formatTime(job.last_run_at || job.last_run) + (job.last_run_status ? " · " + namespace.titleCase(job.last_run_status) : "")
                : t("integrations-never", "never");
            var statusText = job.status ? namespace.titleCase(job.status) : "pending";
            return '<article class="integrations-access-card" data-etl-job-id="' + namespace.escapeHtml(job.id) + '">' +
                '<div class="integrations-access-card-head"><span class="integrations-access-card-title">' +
                namespace.escapeHtml(job.name) + '</span>' + badge(job.status || "pending") + '</div>' +
                '<div class="integrations-access-card-meta">' +
                namespace.escapeHtml(t("integrations-etl-jobs-source-label", "From { $source }", { source: job.source || "—" }) + " · " +
                    t("integrations-etl-jobs-destination-label", "To { $destination }", { destination: job.destination || "—" })) + '</div>' +
                '<div class="integrations-access-card-meta">' +
                namespace.escapeHtml(t("integrations-etl-jobs-schedule-value", "Schedule: { $value }", { value: job.schedule || "manual" }) + " · " +
                    t("integrations-etl-jobs-last-run", "Last run: { $value }", { value: lastRun }) + " · " +
                    t("integrations-etl-jobs-runs", "{ $count } runs", { count: Number(job.run_count) || 0 }) + " · " +
                    t("integrations-etl-jobs-status", "Status: { $status }", { status: statusText })) + '</div>' +
                '<div class="integrations-access-card-actions">' +
                '<button class="integrations-button integrations-button-subtle" type="button" data-action="etl-job-run" data-job-id="' + namespace.escapeHtml(job.id) + '">' +
                namespace.escapeHtml(t("integrations-etl-jobs-run", "Run now")) + '</button>' +
                '<button class="integrations-button integrations-button-subtle" type="button" data-action="etl-job-delete" data-job-id="' + namespace.escapeHtml(job.id) + '">' +
                namespace.escapeHtml(t("integrations-etl-jobs-delete", "Delete")) + '</button></div></article>';
        }).join("");
    }

    async function loadConnectors(root) {
        var etl = etlState(root);
        if (!etl) return;
        if (!botId()) await namespace.fetchContext(root);
        if (!botId()) {
            var missing = root.querySelector("[data-connector-status]");
            if (missing) missing.textContent = t("integrations-etl-need-workspace", "Open this app inside a bot workspace to manage connectors and ETL jobs.");
            return;
        }
        etl.connectorsStatus = "loading";
        var status = root.querySelector("[data-connector-status]");
        if (status) status.textContent = t("integrations-connectors-loading", "Loading connectors…");
        try {
            var payload = await namespace.fetchJson(withBot(CONNECTOR_BASE));
            etl.connectors = Array.isArray(payload.items) ? payload.items : [];
            etl.connectorsStatus = "ready";
        } catch (error) {
            etl.connectorsStatus = "error";
            if (status) status.textContent = namespace.requestFailure(error, t("integrations-connectors-failed", "Could not complete the connector request."));
            return;
        }
        renderConnectors(root);
    }

    async function loadJobs(root) {
        var etl = etlState(root);
        if (!etl) return;
        if (!botId()) await namespace.fetchContext(root);
        if (!botId()) {
            var missing = root.querySelector("[data-etl-status]");
            if (missing) missing.textContent = t("integrations-etl-need-workspace", "Open this app inside a bot workspace to manage connectors and ETL jobs.");
            return;
        }
        etl.jobsStatus = "loading";
        var status = root.querySelector("[data-etl-status]");
        if (status) status.textContent = t("integrations-etl-jobs-loading", "Loading ETL jobs…");
        try {
            var payload = await namespace.fetchJson(withBot(ETL_BASE));
            etl.jobs = Array.isArray(payload.items) ? payload.items : [];
            etl.jobsStatus = "ready";
        } catch (error) {
            etl.jobsStatus = "error";
            if (status) status.textContent = namespace.requestFailure(error, t("integrations-etl-jobs-failed", "Could not complete the ETL request."));
            return;
        }
        renderJobs(root);
    }

    async function submitConnector(root, form) {
        setError(root, "[data-connector-error]", "");
        var nameInput = form.querySelector('[name="name"]');
        var name = nameInput ? String(nameInput.value || "").trim() : "";
        if (!name) {
            setError(root, "[data-connector-error]", t("integrations-connectors-name-required", "Enter a connector name."));
            if (nameInput) nameInput.focus();
            return;
        }
        var submit = form.querySelector('button[type="submit"]');
        if (submit) submit.disabled = true;
        try {
            await namespace.fetchJson(withBot(CONNECTOR_BASE), {
                method: "POST",
                body: {
                    bot_id: botId(),
                    name: name,
                    connector_type: form.querySelector('[name="connector_type"]') ? form.querySelector('[name="connector_type"]').value : "rest_api",
                    description: form.querySelector('[name="description"]') ? String(form.querySelector('[name="description"]').value || "").trim() : "",
                    schedule: form.querySelector('[name="schedule"]') ? String(form.querySelector('[name="schedule"]').value || "").trim() : ""
                }
            });
            form.reset();
            await loadConnectors(root);
            namespace.announce(root, t("integrations-connectors-created", "Connector created."));
        } catch (error) {
            setError(root, "[data-connector-error]", namespace.requestFailure(error, t("integrations-connectors-failed", "Could not complete the connector request.")));
        } finally {
            if (submit) submit.disabled = false;
        }
    }

    async function submitJob(root, form) {
        setError(root, "[data-etl-error]", "");
        var nameInput = form.querySelector('[name="name"]');
        var name = nameInput ? String(nameInput.value || "").trim() : "";
        var sourceInput = form.querySelector('[name="source"]');
        var destinationInput = form.querySelector('[name="destination"]');
        var source = sourceInput ? String(sourceInput.value || "") : "";
        var destination = destinationInput ? String(destinationInput.value || "") : "";
        if (!name) {
            setError(root, "[data-etl-error]", t("integrations-etl-jobs-name-required", "Enter an ETL job name."));
            if (nameInput) nameInput.focus();
            return;
        }
        if (!source || !destination) {
            setError(root, "[data-etl-error]", t("integrations-etl-jobs-connectors-required", "Create and select a source and destination connector."));
            return;
        }
        var transformInput = form.querySelector('[name="transform"]');
        var transform = transformInput ? String(transformInput.value || "").trim() : "";
        if (transform) {
            try { JSON.parse(transform); } catch (error) {
                setError(root, "[data-etl-error]", t("integrations-etl-jobs-transform-invalid", "Transform configuration must be valid JSON."));
                if (transformInput) transformInput.focus();
                return;
            }
        }
        var submit = form.querySelector('button[type="submit"]');
        if (submit) submit.disabled = true;
        try {
            await namespace.fetchJson(withBot(ETL_BASE), {
                method: "POST",
                body: {
                    bot_id: botId(),
                    name: name,
                    source: source,
                    destination: destination,
                    schedule: form.querySelector('[name="schedule"]') ? String(form.querySelector('[name="schedule"]').value || "").trim() : "",
                    transform: transform
                }
            });
            form.reset();
            await loadJobs(root);
            namespace.announce(root, t("integrations-etl-jobs-created", "ETL job created."));
        } catch (error) {
            setError(root, "[data-etl-error]", namespace.requestFailure(error, t("integrations-etl-jobs-failed", "Could not complete the ETL request.")));
        } finally {
            if (submit) submit.disabled = false;
        }
    }

    async function testConnector(root, button, id) {
        setError(root, "[data-connector-error]", "");
        if (button) { button.disabled = true; button.textContent = t("integrations-connectors-testing", "Testing…"); }
        try {
            await namespace.fetchJson(withBot(CONNECTOR_BASE + "/" + encodeURIComponent(id) + "/test"), { method: "POST", body: {} });
            await loadConnectors(root);
            namespace.announce(root, t("integrations-connectors-tested", "Connector test: ready."));
        } catch (error) {
            setError(root, "[data-connector-error]", namespace.requestFailure(error, t("integrations-connectors-failed", "Could not complete the connector request.")));
        } finally {
            if (button && button.isConnected) { button.disabled = false; button.textContent = t("integrations-connectors-test", "Test"); }
        }
    }

    async function syncConnector(root, button, id) {
        setError(root, "[data-connector-error]", "");
        if (button) { button.disabled = true; button.textContent = t("integrations-connectors-syncing", "Syncing…"); }
        try {
            await namespace.fetchJson(withBot(CONNECTOR_BASE + "/" + encodeURIComponent(id) + "/sync"), { method: "POST", body: {} });
            await loadConnectors(root);
            namespace.announce(root, t("integrations-connectors-synced", "Sync completed."));
        } catch (error) {
            setError(root, "[data-connector-error]", namespace.requestFailure(error, t("integrations-connectors-failed", "Could not complete the connector request.")));
        } finally {
            if (button && button.isConnected) { button.disabled = false; button.textContent = t("integrations-connectors-sync", "Sync"); }
        }
    }

    async function runJob(root, button, id) {
        setError(root, "[data-etl-error]", "");
        if (button) { button.disabled = true; button.textContent = t("integrations-etl-jobs-running", "Running…"); }
        try {
            await namespace.fetchJson(withBot(ETL_BASE + "/" + encodeURIComponent(id) + "/run"), { method: "POST", body: {} });
            await Promise.all([loadJobs(root), loadConnectors(root)]);
            namespace.announce(root, t("integrations-etl-jobs-ran", "ETL job completed."));
        } catch (error) {
            setError(root, "[data-etl-error]", namespace.requestFailure(error, t("integrations-etl-jobs-failed", "Could not complete the ETL request.")));
        } finally {
            if (button && button.isConnected) { button.disabled = false; button.textContent = t("integrations-etl-jobs-run", "Run now"); }
        }
    }

    async function deleteJob(root, id) {
        try {
            await namespace.fetchJson(withBot(ETL_BASE + "/" + encodeURIComponent(id)), { method: "DELETE" });
            await loadJobs(root);
            namespace.announce(root, t("integrations-etl-jobs-deleted", "ETL job deleted."));
        } catch (error) {
            setError(root, "[data-etl-error]", namespace.requestFailure(error, t("integrations-etl-jobs-failed", "Could not complete the ETL request.")));
        }
    }

    function handleClick(root, event) {
        var button = event.target && event.target.closest ? event.target.closest("[data-action]") : null;
        if (!button || !root.contains(button)) return;
        var action = button.getAttribute("data-action");
        if (action === "etl-connectors-refresh") loadConnectors(root);
        else if (action === "etl-jobs-refresh") loadJobs(root);
        else if (action === "etl-connector-test" && button.dataset.connectorId) testConnector(root, button, button.dataset.connectorId);
        else if (action === "etl-connector-sync" && button.dataset.connectorId) syncConnector(root, button, button.dataset.connectorId);
        else if (action === "etl-job-run" && button.dataset.jobId) runJob(root, button, button.dataset.jobId);
        else if (action === "etl-job-delete" && button.dataset.jobId) deleteJob(root, button.dataset.jobId);
    }

    function handleSubmit(root, event) {
        var form = event.target;
        if (!form || !form.matches) return;
        if (form.matches("[data-connector-form]")) {
            event.preventDefault();
            submitConnector(root, form);
        } else if (form.matches("[data-etl-form]")) {
            event.preventDefault();
            submitJob(root, form);
        }
    }

    namespace.installEtlPanel = function (root) {
        if (!root || root.dataset.etlPanelReady === "true") return;
        root.dataset.etlPanelReady = "true";
        var listen = typeof namespace.listenRoot === "function"
            ? function (type, handler) { namespace.listenRoot(root, root, type, handler); }
            : function (type, handler) { root.addEventListener(type, handler); };
        listen("click", function (event) { handleClick(root, event); });
        listen("submit", function (event) { handleSubmit(root, event); });
    };

    namespace.activateEtlPanel = function (root) {
        namespace.installEtlPanel(root);
        var etl = etlState(root);
        if (!etl) return;
        if (etl.connectorsStatus === "idle") loadConnectors(root);
        if (etl.jobsStatus === "idle") loadJobs(root);
    };

    namespace.reloadEtlPanels = function (root) {
        if (!root) return;
        etlState(root);
        loadConnectors(root);
        loadJobs(root);
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});

"use strict";

/* Jobs tab — the new-job form view and submit (#3145).
   State and lookups live in `11f_jobs_form_state.js`; this half only writes the
   DOM from that state and posts the body the route expects. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.jobsT(key, fallback, params);
    }

    function formRegion(root) {
        return root.querySelector("[data-jobs-new]");
    }

    namespace.jobsFormToggle = function (root, mode) {
        var form = namespace.jobsForm(root);
        if (!form) {
            return;
        }
        form.open = !form.open;
        if (form.open && mode) {
            form.mode = mode;
        }
        if (form.open) {
            form.error = "";
            form.notice = "";
            form.errorFields = [];
            namespace.jobsFormLoadProviders(root);
        }
        namespace.jobsRenderForm(root);
        if (form.open) {
            var region = formRegion(root);
            if (region) {
                region.scrollIntoView({ block: "nearest" });
            }
        }
    };

    function toggleGroup(root, name, visible) {
        var group = root.querySelector('[data-jobs-group="' + name + '"]');
        if (group) {
            group.hidden = !visible;
        }
    }

    function fillSelect(select, options, value) {
        if (!select) {
            return;
        }
        select.innerHTML = "";
        options.forEach(function (option) {
            var element = document.createElement("option");
            element.value = option.value;
            element.textContent = option.label;
            select.appendChild(element);
        });
        select.value = value || "";
        select.disabled = !options.length;
    }

    namespace.jobsRenderForm = function (root) {
        var jobs = namespace.jobsState(root);
        var form = jobs ? jobs.form : null;
        var region = formRegion(root);
        if (!jobs || !form || !region) {
            return;
        }
        region.hidden = !form.open;
        if (!form.open) {
            return;
        }
        region.setAttribute("aria-busy", String(form.status === "submitting"));
        var isExport = form.mode === "export";
        var isSharePoint = form.provider === "sharepoint";
        toggleGroup(root, "export-only", isExport);
        toggleGroup(root, "gb-file", isExport && !!form.provider);
        toggleGroup(root, "provider-folder", isExport && !isSharePoint && !!form.provider);
        toggleGroup(root, "sharepoint", isSharePoint);
        toggleGroup(root, "mapping", isSharePoint && form.mode === "import");

        var providerOptions = namespace.jobsProviderOptions(root);
        fillSelect(root.querySelector("[data-jobs-provider]"), providerOptions.map(function (provider) {
            return { value: provider.slug, label: namespace.filesProviderLabel(provider.slug) };
        }), form.provider);
        var providerEmpty = root.querySelector("[data-jobs-provider-empty]");
        if (providerEmpty) {
            providerEmpty.hidden = providerOptions.length > 0;
            providerEmpty.textContent = providerOptions.length ? "" : t(
                "integrations-jobs-provider-empty",
                "No connected provider can run this job. Connect one in the Connected tab."
            );
        }

        var modeSelect = root.querySelector("[data-jobs-mode]");
        if (modeSelect) {
            modeSelect.value = form.mode;
        }
        fillSelect(root.querySelector("[data-jobs-bucket]"), form.buckets.map(function (name) {
            return { value: name, label: name };
        }), form.bucket);
        var keyInput = root.querySelector("[data-jobs-key]");
        if (keyInput && document.activeElement !== keyInput) {
            keyInput.value = form.key;
        }
        var nameInput = root.querySelector("[data-jobs-name]");
        if (nameInput && document.activeElement !== nameInput) {
            nameInput.value = form.name;
        }
        fillSelect(root.querySelector("[data-jobs-site]"), form.sites.map(function (site) {
            return { value: site.id, label: site.name };
        }), form.siteId);
        fillSelect(root.querySelector("[data-jobs-list]"), form.lists.map(function (list) {
            return { value: list.id, label: list.name };
        }), form.listId);
        var policySelect = root.querySelector("[data-jobs-policy]");
        if (policySelect) {
            policySelect.value = form.policy;
        }
        var dryRun = root.querySelector("[data-jobs-dry-run]");
        if (dryRun) {
            dryRun.checked = form.dryRun === true;
            dryRun.disabled = !isSharePoint;
        }
        var schedule = root.querySelector("[data-jobs-schedule]");
        if (schedule) {
            if (document.activeElement !== schedule) {
                schedule.value = form.schedule;
            }
            schedule.disabled = isSharePoint;
        }
        namespace.jobsRenderMapping(root);
        var errorRegion = root.querySelector("[data-jobs-form-error]");
        if (errorRegion) {
            errorRegion.hidden = !form.error;
            errorRegion.textContent = form.error || "";
        }
        var noticeRegion = root.querySelector("[data-jobs-form-notice]");
        if (noticeRegion) {
            noticeRegion.hidden = !form.notice;
            noticeRegion.textContent = form.notice || "";
        }
        var submit = root.querySelector("[data-jobs-submit]");
        if (submit) {
            submit.disabled = form.status === "submitting" || !providerOptions.length;
            submit.setAttribute("aria-busy", String(form.status === "submitting"));
            submit.textContent = form.status === "submitting"
                ? t("integrations-jobs-run-running", "Starting…")
                : t("integrations-jobs-run", "Start job");
        }
        namespace.jobsRenderPicker(root, "provider");
        namespace.jobsRenderPicker(root, "files");
    };

    namespace.jobsRenderMapping = function (root) {
        var form = namespace.jobsForm(root);
        var region = root.querySelector("[data-jobs-mapping]");
        if (!form || !region) {
            return;
        }
        var signature = [form.siteId, form.listId, form.columnsStatus, form.columns.length].join("|");
        if (signature === form.mappingSignature) {
            return;
        }
        form.mappingSignature = signature;
        region.innerHTML = "";
        if (form.columnsStatus === "loading") {
            region.textContent = t("integrations-jobs-sharepoint-loading", "Loading…");
            return;
        }
        if (form.columnsStatus === "error") {
            var failure = document.createElement("p");
            failure.className = "integrations-jobs-picker-note is-error";
            failure.setAttribute("role", "alert");
            failure.textContent = form.columnsError;
            region.appendChild(failure);
            return;
        }
        if (!form.columns.length) {
            var empty = document.createElement("p");
            empty.className = "integrations-jobs-picker-note";
            empty.textContent = t(
                "integrations-jobs-sharepoint-columns-empty",
                "Choose a list to see its columns."
            );
            region.appendChild(empty);
            return;
        }
        form.columns.forEach(function (column) {
            var entry = form.mapping[column.internal] || { selected: true, header: column.internal };
            var row = document.createElement("div");
            row.className = "integrations-jobs-map-row";
            var checkbox = document.createElement("input");
            checkbox.type = "checkbox";
            checkbox.checked = entry.selected !== false;
            checkbox.setAttribute("data-jobs-map-toggle", column.internal);
            checkbox.setAttribute("aria-label", column.display);
            row.appendChild(checkbox);
            var label = document.createElement("span");
            label.className = "integrations-jobs-map-label";
            label.textContent = column.display;
            var code = document.createElement("code");
            code.className = "integrations-jobs-code";
            code.textContent = column.internal;
            label.appendChild(code);
            if (column.required) {
                var required = document.createElement("span");
                required.className = "integrations-jobs-map-required";
                required.textContent = "*";
                required.setAttribute("aria-hidden", "true");
                label.appendChild(required);
            }
            row.appendChild(label);
            var header = document.createElement("input");
            header.type = "text";
            header.className = "integrations-jobs-map-header";
            header.value = entry.header || column.internal;
            header.setAttribute("data-jobs-map-header", column.internal);
            header.setAttribute("aria-label", t("integrations-jobs-mapping-header", "CSV header"));
            row.appendChild(header);
            region.appendChild(row);
        });
    };

    /* ---- submit ---- */

    function mappingPayload(form) {
        return form.columns.filter(function (column) {
            var entry = form.mapping[column.internal];
            return entry && entry.selected !== false;
        }).map(function (column) {
            var entry = form.mapping[column.internal] || {};
            return {
                source: namespace.text(entry.header, "") || column.internal,
                target: column.internal
            };
        });
    }

    function markInvalid(root, fields) {
        Array.prototype.forEach.call(root.querySelectorAll("[data-jobs-field]"), function (input) {
            var key = input.getAttribute("data-jobs-field");
            if (fields.indexOf(key) !== -1) {
                input.setAttribute("aria-invalid", "true");
            } else {
                input.removeAttribute("aria-invalid");
            }
        });
    }

    namespace.jobsFormSubmit = async function (root) {
        var jobs = namespace.jobsState(root);
        var form = jobs ? jobs.form : null;
        if (!jobs || !form || form.status === "submitting") {
            return;
        }
        form.error = "";
        form.errorFields = [];
        var missing = [];
        if (!form.provider) {
            missing.push("provider");
        }
        if (!form.bucket) {
            missing.push("bucket");
        }
        if (!form.key.trim()) {
            missing.push("key");
        }
        var isSharePoint = form.provider === "sharepoint";
        if (isSharePoint && (!form.siteId || !form.listId)) {
            missing.push("list");
        }
        if (missing.length) {
            form.errorFields = missing;
            form.error = t("integrations-jobs-field-required", "Fill the required fields.");
            markInvalid(root, missing);
            namespace.jobsRenderForm(root);
            return;
        }
        markInvalid(root, []);
        var url;
        var body;
        if (form.mode === "export") {
            url = namespace.jobsProviderExportUrl(form.provider);
            if (!url) {
                return;
            }
            if (isSharePoint) {
                /* No mapping is sent: the route auto-maps the CSV headers to the
                   list columns and answers a typed 422 when one does not match
                   (`routes_sharepoint_transfers.rs:193-216`). */
                body = {
                    bucket: form.bucket,
                    key: form.key.trim(),
                    site_id: form.siteId,
                    list_id: form.listId,
                    conflict: form.policy,
                    dry_run: form.dryRun === true
                };
            } else {
                body = {
                    bucket: form.bucket,
                    key: form.key.trim(),
                    folder_id: namespace.jobsPickerCurrentId(root, "provider") || "",
                    conflict: form.policy
                };
                if (form.name.trim()) {
                    body.name = form.name.trim();
                }
            }
        } else {
            url = namespace.jobsUrls.sharepointImport;
            body = {
                site_id: form.siteId,
                list_id: form.listId,
                destination_bucket: form.bucket,
                destination_key: form.key.trim(),
                mapping: mappingPayload(form),
                conflict: form.policy,
                dry_run: form.dryRun === true
            };
            if (!body.mapping.length) {
                delete body.mapping;
            }
        }
        if (form.schedule.trim() && !isSharePoint) {
            body.schedule = form.schedule.trim();
        }
        form.status = "submitting";
        namespace.jobsRenderForm(root);
        try {
            var payload = await namespace.jobsFetch(url, { method: "POST", body: body });
            var id = namespace.text(payload.job_id, "");
            form.status = "idle";
            form.notice = t("integrations-jobs-notice-created", "Job started: {id}", { id: id || "—" });
            namespace.jobsAudit("create", {
                provider: form.provider,
                direction: form.mode,
                dry_run: form.dryRun === true ? 1 : 0,
                destination: form.bucket
            });
            await namespace.jobsLoadList(root);
            namespace.jobsRenderForm(root);
            if (id) {
                namespace.jobsOpenDetail(root, id);
            }
        } catch (error) {
            form.status = "idle";
            form.error = namespace.jobsErrorMessage(error);
            form.errorFields = error && error.body && Array.isArray(error.body.errors)
                ? error.body.errors.map(function (entry) {
                    return namespace.text(entry && entry.field, "");
                }).filter(function (field) { return !!field; })
                : [];
            namespace.jobsAudit("create_error", {
                provider: form.provider,
                code: namespace.text(error && error.code, ""),
                status: Number(error && error.status) || 0
            });
            namespace.jobsRenderForm(root);
        }
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});

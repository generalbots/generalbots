"use strict";

(function (namespace) {
    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function isAwsProvider(provider) {
        var id = provider.id.toLowerCase();
        var name = provider.name.toLowerCase();
        return id === "aws" || id.indexOf("aws-") === 0 || id === "amazon-web-services" ||
            name === "aws" || name.indexOf("aws ") === 0 || name === "amazon web services";
    }

    function collectGuidance(value, output) {
        if (typeof value === "string" && value.trim()) {
            output.push(value.trim());
        } else if (Array.isArray(value)) {
            value.forEach(function (entry) { collectGuidance(entry, output); });
        } else if (value && typeof value === "object") {
            Object.keys(value).forEach(function (key) { collectGuidance(value[key], output); });
        }
        return output;
    }

    function awsFallbackFields() {
        return [
            { name: "access_key_id", label: "Access Key ID", required: true, secret: false },
            { name: "secret_access_key", label: "Secret Access Key", required: true, secret: true },
            { name: "session_token", label: "Session Token", required: false, secret: true },
            { name: "region", label: "Region", required: true, secret: false }
        ];
    }

    function fieldSource(provider) {
        var fields = provider.auth.fields;
        if (Array.isArray(fields)) {
            return fields;
        }
        if (fields && typeof fields === "object") {
            return Object.keys(fields).map(function (key) {
                var field = fields[key];
                return field && typeof field === "object" ? Object.assign({ name: key }, field) : { name: key, type: field };
            });
        }
        return isAwsProvider(provider) ? awsFallbackFields() : [];
    }

    function normalizeField(field, provider) {
        var source = typeof field === "string" ? { name: field } :
            (field && typeof field === "object" ? field : {});
        var key = namespace.text(source.name || source.key || source.id, "credential");
        var awsLabels = {
            "access_key_id": "Access Key ID",
            "aws_access_key_id": "Access Key ID",
            "secret_access_key": "Secret Access Key",
            "aws_secret_access_key": "Secret Access Key",
            "session_token": "Session Token",
            "aws_session_token": "Session Token",
            "region": "Region",
            "aws_region": "Region"
        };
        var isAws = isAwsProvider(provider);
        var label = namespace.text(source.label, isAws && awsLabels[key.toLowerCase()] ? awsLabels[key.toLowerCase()] : namespace.titleCase(key));
        var secret = source.secret === true || source.sensitive === true || source.is_secret === true ||
            String(source.type || "").toLowerCase() === "password" ||
            /(secret|password|token|private[_-]?key|api[_-]?key)/i.test(key);
        var sessionToken = isAws && ["session_token", "aws_session_token"].indexOf(key.toLowerCase()) !== -1;
        var required = typeof source.required === "boolean" ? source.required :
            (typeof source.optional === "boolean" ? !source.optional : !sessionToken);
        return {
            key: key,
            label: label,
            secret: secret,
            required: required,
            description: namespace.text(source.description || source.help || source.instructions, "")
        };
    }

    function fieldMetadata(field) {
        var kindKey = field.secret ? "integrations-field-secret" : "integrations-field-configuration";
        var kindFallback = field.secret ? "Secret" : "Configuration";
        var needKey = field.required ? "integrations-field-required" : "integrations-field-optional";
        var needFallback = field.required ? "Required" : "Optional";
        return "<span>" + namespace.escapeHtml(t(kindKey, kindFallback)) + "</span>" +
            "<span>" + namespace.escapeHtml(t(needKey, needFallback)) + "</span>";
    }

    function fieldPlaceholder(field) {
        return field.secret
            ? t("integrations-field-secret-placeholder", "Stored in the secrets vault")
            : t("integrations-field-value-placeholder", "Value stored with the connection");
    }

    function fieldAriaLabel(field) {
        var kind = field.secret
            ? t("integrations-field-aria-secret", "secret")
            : t("integrations-field-aria-configuration", "configuration");
        var need = field.required
            ? t("integrations-field-required", "Required")
            : t("integrations-field-optional", "Optional");
        return field.label + ", " + kind + ", " + need;
    }

    function renderFields(provider) {
        var fields = fieldSource(provider).map(function (field) { return normalizeField(field, provider); });
        if (!fields.length) {
            return '<p class="integrations-readonly-note">No credential fields are declared for this provider.</p>';
        }
        return '<div class="integrations-field-list">' + fields.map(function (field) {
            var type = field.secret ? "password" : "text";
            return '<label class="integrations-field"><span class="integrations-field-label"><span>' + namespace.escapeHtml(field.label) + '</span>' +
                '<span class="integrations-field-meta">' + fieldMetadata(field) + '</span></span>' +
                '<input type="' + type + '" disabled autocomplete="' + (field.secret ? "new-password" : "off") + '" ' +
                'placeholder="' + namespace.escapeHtml(fieldPlaceholder(field)) + '" aria-label="' + namespace.escapeHtml(fieldAriaLabel(field)) + '">' +
                (field.description ? '<span class="integrations-field-help">' + namespace.escapeHtml(field.description) + '</span>' : '') + '</label>';
        }).join("") + '</div>';
    }

    function renderGuidance(value, fallback) {
        var items = collectGuidance(value, []);
        if (!items.length && fallback) {
            items.push(fallback);
        }
        if (!items.length) {
            return '<p class="integrations-readonly-note">No guidance was published for this provider.</p>';
        }
        return '<ul class="integrations-guidance">' + items.map(function (item) {
            return '<li>' + namespace.escapeHtml(item) + '</li>';
        }).join("") + '</ul>';
    }

    function renderSetupSteps(value, fallback) {
        var items = collectGuidance(value, []);
        if (!items.length && fallback) {
            items.push(fallback);
        }
        if (!items.length) {
            return '<p class="integrations-readonly-note">No setup steps were published for this provider.</p>';
        }
        return '<ol class="integrations-guidance integrations-setup-steps">' + items.map(function (item) {
            return '<li>' + namespace.escapeHtml(item) + '</li>';
        }).join("") + '</ol>';
    }

    function normalizeParams(params) {
        if (params && typeof params === "object" && !Array.isArray(params) && params.properties && typeof params.properties === "object") {
            var requiredNames = Array.isArray(params.required) ? params.required : [];
            return Object.keys(params.properties).map(function (key) {
                var definition = params.properties[key];
                var normalized = definition && typeof definition === "object" ? Object.assign({ name: key }, definition) : { name: key, type: definition };
                normalized.required = requiredNames.indexOf(key) !== -1;
                return normalized;
            });
        }
        if (Array.isArray(params)) {
            return params.map(function (param) {
                return typeof param === "string" ? { name: param } :
                    (param && typeof param === "object" ? param : {});
            });
        }
        if (params && typeof params === "object") {
            return Object.keys(params).map(function (key) {
                var param = params[key];
                return param && typeof param === "object" ? Object.assign({ name: key }, param) : { name: key, type: param };
            });
        }
        return [];
    }

    function actionPill(label, className) {
        return '<span class="integrations-pill' + (className ? " " + className : "") + '">' + namespace.escapeHtml(label) + '</span>';
    }

    function sourceClass(kind) {
        return "is-source-" + String(namespace.sourceKind(kind)).replace(/:/g, "-");
    }

    function renderProviderSourceSection(provider) {
        var kind = namespace.sourceKind(provider.source);
        return '<section class="integrations-detail-section integrations-source-section">' +
            '<div class="integrations-detail-section-head"><h4>' +
            namespace.escapeHtml(t("integrations-source-detail-title", "Source and provenance")) + '</h4>' +
            '<span>' + namespace.escapeHtml(namespace.providerSourceLabel(kind)) + '</span></div>' +
            '<div class="integrations-source-detail">' +
            '<span class="integrations-source-pill ' + sourceClass(kind) + '">' +
            namespace.escapeHtml(namespace.providerSourceLabel(kind)) + '</span>' +
            '<p class="integrations-readonly-note">' +
            namespace.escapeHtml(namespace.providerSourceDescription(kind)) + '</p></div></section>';
    }

    function renderActions(provider) {
        if (!provider.actions.length) {
            return '<p class="integrations-readonly-note">No actions are declared for this provider.</p>';
        }
        return '<div class="integrations-action-list">' + provider.actions.map(function (action) {
            var verb = namespace.text(action.verb, "ACTION").toUpperCase();
            var title = namespace.text(action.label || action.name, verb);
            var risk = namespace.titleCase(action.risk, "Unspecified risk");
            var params = normalizeParams(action.params);
            var surfaces = Array.isArray(action.surfaces) ? action.surfaces : [];
            var badges = actionPill(risk, "") +
                actionPill(action.requires_approval === true ? "Approval required" : "No approval", "") +
                actionPill(action.implemented === true ? "Implemented" : "Planned", action.implemented === true ? "is-must" : "") +
                actionPill(namespace.providerSourceLabel(action.source), sourceClass(action.source));
            var usable = action.implemented === true;
            var runButton = '<button class="integrations-button integrations-button-subtle integrations-run-button" type="button" data-run-action="' +
                namespace.escapeHtml(action.name) + '" data-provider-slug="' + namespace.escapeHtml(provider.id) + '"' +
                (usable ? '' : ' disabled aria-disabled="true" data-planned="true" title="' + namespace.escapeHtml(t("integrations-action-unavailable", "Unavailable")) + '"') + '>' +
                namespace.escapeHtml(usable ? "Run" : t("integrations-action-unavailable", "Unavailable")) + '</button>';
            var detailParts = params.map(function (param) {
                var name = namespace.text(param.name || param.key, "parameter");
                var type = namespace.text(param.type, "value");
                var required = param.required === true ? ", required" : "";
                return actionPill(name + ": " + type + required, "");
            }).join("") + surfaces.map(function (surface) {
                return actionPill("Surface: " + namespace.titleCase(surface), "");
            }).join("");
            return '<article class="integrations-action"><div class="integrations-action-head">' +
                '<div class="integrations-action-title"><span class="integrations-action-verb">' + namespace.escapeHtml(verb) + '</span>' +
                '<strong>' + namespace.escapeHtml(title) + '</strong></div><div class="integrations-action-badges">' + badges + runButton + '</div></div>' +
                (action.summary ? '<p>' + namespace.escapeHtml(action.summary) + '</p>' : '') +
                (detailParts ? '<details class="integrations-action-details"><summary>Parameters and surfaces</summary><div class="integrations-param-list">' + detailParts + '</div></details>' : '') +
                '</article>';
        }).join("") + '</div>';
    }

    function renderBankingSection(provider) {
        var profile = provider && provider.banking && typeof provider.banking === "object" ? provider.banking : null;
        if (!profile) return "";
        var regions = Array.isArray(profile.regions) ? profile.regions.join(", ") : "";
        var accountTypes = Array.isArray(profile.account_types)
            ? profile.account_types.map(function (value) { return namespace.titleCase(value, String(value)); }).join(", ")
            : "";
        var readActions = Array.isArray(profile.read_actions) ? profile.read_actions : [];
        var unspecified = t("integrations-banking-not-specified", "Not specified");
        var permissions = readActions.length ? readActions.join(", ") : t("integrations-banking-no-permissions", "No read permissions declared");
        return '<section class="integrations-detail-section" data-banking-profile>' +
            '<div class="integrations-detail-section-head"><h4>' + namespace.escapeHtml(t("integrations-banking-profile-title", "Banking access")) + '</h4>' +
            '<span>' + namespace.escapeHtml(t("integrations-banking-read-only", "Read-only")) + '</span></div>' +
            '<dl class="integrations-detail-meta">' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-location", "Supported location")) + '</dt><dd>' + namespace.escapeHtml(regions || unspecified) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-account-types", "Account types")) + '</dt><dd>' + namespace.escapeHtml(accountTypes || unspecified) + '</dd></div>' +
            '<div><dt>' + namespace.escapeHtml(t("integrations-banking-permissions", "Read permissions")) + '</dt><dd>' + namespace.escapeHtml(permissions) + '</dd></div>' +
            '</dl>' + renderBankingEligibility(provider, profile, permissions) +
            '<p class="integrations-readonly-note">' +
            namespace.escapeHtml(t("integrations-banking-safety-note", "Opening details or changing filters never starts consent, import, payment or transfer.")) + '</p></section>';
    }

    function renderBankingEligibility(provider, profile, permissions) {
        var providerId = namespace.text(provider && provider.id, "").toLowerCase();
        var items = [];
        if (providerId === "plaid") {
            items.push(t("integrations-banking-plaid-coverage", "Plaid supports selected US and Canadian institutions; eligibility is verified per institution, account and Transactions product."));
            items.push(t("integrations-banking-account-separate", "Institution, account identity and currency are kept separate for every selected account."));
            items.push(t("integrations-banking-checklist-title", "Before import"));
            items.push(t("integrations-banking-missing-transactions-product", "The Transactions product is not enabled for this institution."));
            items.push(t("integrations-banking-missing-permission", "The grant is missing account, balance or transaction read permission. Reauthorize and allow those read scopes."));
            items.push(t("integrations-banking-unsupported-account", "This account type is not supported for read-only transaction import."));
            items.push(t("integrations-banking-selected-accounts", "Selected accounts: { $accounts }", { accounts: permissions }));
        } else if (Array.isArray(profile && profile.regions) && profile.regions.indexOf("US") !== -1) {
            items.push(t("integrations-banking-account-separate", "Institution, account identity and currency are kept separate for every selected account."));
        }
        if (!items.length) return "";
        return '<div class="integrations-readonly-note" data-banking-eligibility role="status" aria-live="polite">' +
            items.map(function (item) { return '<p>' + namespace.escapeHtml(item) + '</p>'; }).join("") + '</div>';
    }

    function providerMark(provider) {
        var name = namespace.text(provider.name, "IN");
        var mark = name.split(/\s+/).slice(0, 2).map(function (part) { return part.charAt(0); }).join("").toUpperCase();
        return '<span class="integrations-provider-mark" aria-hidden="true">' + namespace.escapeHtml(mark) + '</span>';
    }

    // #3235 — the connect form is offered for every provider something in the
    // control plane consumes: a live adapter (`llm_available`) or a channel /
    // carrier module (`botwhatsapp`, `botmsteams`, `botbasic_comms`). A
    // provider with neither stays read-only ("Configuration requires adapter")
    // because collecting a secret nothing reads would be a lie. Storing the
    // credentials and serving them to the assistant are different questions:
    // the WhatsApp/Teams/carrier seeds declare no LLM action, yet their
    // connection is the only place the channel still reads its keys.
    function canStoreCredentials(provider) {
        if (!provider) {
            return false;
        }
        if (provider.llm_available === true) {
            return true;
        }
        var moduleName = String(provider.module || "").trim().toLowerCase();
        return moduleName !== "" && moduleName !== "core";
    }

    function collectFieldValues(provider, form, secrets, configuration) {
        fieldSource(provider).forEach(function (rawField) {
            var field = normalizeField(rawField, provider);
            var input = form.elements[field.key];
            if (!input) {
                return;
            }
            var value = String(input.value || "").trim();
            if (!value) {
                return;
            }
            if (field.secret) {
                secrets[field.key] = String(input.value);
            } else {
                configuration[field.key] = String(input.value);
            }
        });
    }

    function clearFieldErrors(form) {
        Array.prototype.forEach.call(form.querySelectorAll("[data-field-error]"), function (node) {
            node.textContent = "";
            node.hidden = true;
        });
        Array.prototype.forEach.call(form.querySelectorAll("input[aria-invalid], select[aria-invalid], textarea[aria-invalid]"), function (input) {
            input.removeAttribute("aria-invalid");
        });
    }

    function setFieldError(form, fieldKey, message) {
        var errorNode = form.querySelector('[data-field-error="' + fieldKey.replace(/"/g, '\\"') + '"]');
        var input = form.elements[fieldKey];
        if (errorNode) {
            errorNode.textContent = message;
            errorNode.hidden = !message;
        }
        if (input && input.setAttribute) {
            if (message) {
                input.setAttribute("aria-invalid", "true");
            } else {
                input.removeAttribute("aria-invalid");
            }
        }
    }

    function requiredFieldLabel(provider, fieldKey) {
        if (fieldKey === "display_name") {
            return "Display name";
        }
        var match = fieldSource(provider).map(function (field) { return normalizeField(field, provider); })
            .find(function (field) { return field.key === fieldKey; });
        return match ? match.label : namespace.titleCase(fieldKey);
    }

    function validateConnectForm(provider, form) {
        clearFieldErrors(form);
        var missing = [];
        var displayInput = form.elements.display_name;
        if (displayInput && displayInput.hasAttribute("required") && !String(displayInput.value || "").trim()) {
            missing.push("display_name");
            setFieldError(form, "display_name", "Display name is required.");
        }
        fieldSource(provider).forEach(function (rawField) {
            var field = normalizeField(rawField, provider);
            var input = form.elements[field.key];
            if (!input || !field.required) {
                return;
            }
            if (!String(input.value || "").trim()) {
                missing.push(field.key);
                setFieldError(form, field.key, t("integrations-field-required-error", "{label} is required.", { label: requiredFieldLabel(provider, field.key) }));
            }
        });
        if (missing.length && typeof form.checkValidity === "function") {
            form.checkValidity();
        }
        return { valid: missing.length === 0, missing: missing };
    }

    function clearFormInputs(form, options) {
        var opts = options || {};
        var secretsOnly = opts.secretsOnly === true;
        Array.prototype.forEach.call(form.querySelectorAll("input"), function (input) {
            if (input.type === "hidden" || input.type === "submit" || input.type === "button") {
                return;
            }
            if (secretsOnly && input.type !== "password") {
                return;
            }
            input.value = "";
        });
        if (!secretsOnly && typeof form.reset === "function") {
            form.reset();
        }
        if (secretsOnly) {
            clearFieldErrors(form);
        }
    }

    function connectErrorMessage(error, context) {
        var status = error && typeof error.status === "number" ? error.status : 0;
        if (error && (error.code === "CSRF_MISSING" || /CSRF token/i.test(String(error.message || "")))) {
            return "Security token missing. Reload this page and try again.";
        }
        if (status === 409) {
            return "An active connection for this provider already exists.";
        }
        if (status === 401 || status === 403) {
            return "Your session could not be authorized for this workspace. Sign in again or ask an administrator for access.";
        }
        if (status === 503) {
            return "Credential vault unavailable. Nothing was stored; try again shortly.";
        }
        if (status === 400) {
            if (context && context.fieldName) {
                return context.fieldName + " was rejected by the control plane. Review it and try again.";
            }
            if (context && Array.isArray(context.missingFields) && context.missingFields.length) {
                return "Missing required fields: " + context.missingFields.join(", ") + ".";
            }
            return "Some values were rejected by the control plane. Review the highlighted fields and try again.";
        }
        return "Connection could not be created. The control plane may be unreachable; try again.";
    }

    namespace.detailsHelpers = {
        isAwsProvider: isAwsProvider,
        collectGuidance: collectGuidance,
        renderProviderSourceSection: renderProviderSourceSection,
        renderFields: renderFields,
        renderGuidance: renderGuidance,
        renderSetupSteps: renderSetupSteps,
        renderActions: renderActions,
        renderBankingSection: renderBankingSection,
        fieldSource: fieldSource,
        normalizeField: normalizeField,
        canStoreCredentials: canStoreCredentials,
        fieldMetadata: fieldMetadata,
        fieldPlaceholder: fieldPlaceholder,
        fieldAriaLabel: fieldAriaLabel,
        providerMark: providerMark,
        collectFieldValues: collectFieldValues,
        clearFieldErrors: clearFieldErrors,
        validateConnectForm: validateConnectForm,
        requiredFieldLabel: requiredFieldLabel,
        clearFormInputs: clearFormInputs,
        connectErrorMessage: connectErrorMessage,
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});

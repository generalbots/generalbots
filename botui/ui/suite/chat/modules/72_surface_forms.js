(function () {
    "use strict";

    var SR = window.SurfaceRenderer;
    var element = SR._element;
    var isObject = SR._isObject;

    function fieldInput(field, index) {
        var id = "surface-field-" + index + "-" + Math.random().toString(36).slice(2, 8);
        var wrapper = element("div", "surface-field");
        var label = document.createElement("label");
        label.setAttribute("for", id);
        label.textContent = field.label || field.id || "Field";
        if (field.required) {
            var required = element("span", "surface-required", " *");
            required.setAttribute("aria-hidden", "true");
            label.appendChild(required);
        }
        var type = field.type || "text";
        var input;
        if (type === "textarea") {
            input = document.createElement("textarea");
            input.rows = 3;
        } else if (type === "select") {
            input = document.createElement("select");
            var placeholder = document.createElement("option");
            placeholder.value = "";
            placeholder.textContent = field.placeholder || "Choose…";
            input.appendChild(placeholder);
            (field.options || []).forEach(function (option) {
                var node = document.createElement("option");
                if (isObject(option)) {
                    node.value = option.value;
                    node.textContent = option.label || option.value;
                } else {
                    node.value = option;
                    node.textContent = option;
                }
                input.appendChild(node);
            });
        } else {
            input = document.createElement("input");
            input.type = type === "secret" || type === "number" || type === "date" || type === "email" || type === "password"
                ? (type === "secret" ? "password" : type) : "text";
        }
        input.id = id;
        input.name = field.id || "field_" + index;
        if (field.placeholder && type !== "select") input.placeholder = field.placeholder;
        if (field.required) input.required = true;
        if (input.type === "password") input.autocomplete = "off";
        else if (field.value !== undefined && field.value !== null) input.value = field.value;
        wrapper.appendChild(label);
        wrapper.appendChild(input);
        if (field.help) {
            var help = element("div", "surface-help", field.help);
            help.id = id + "-help";
            input.setAttribute("aria-describedby", help.id);
            wrapper.appendChild(help);
        }
        return wrapper;
    }

    function renderForm(component, context, onSubmit) {
        var form = document.createElement("form");
        form.className = "surface-form";
        form.noValidate = true;
        if (component.title) form.appendChild(element("h4", "", component.title));
        var fields = Array.isArray(component.fields) ? component.fields : [];
        fields.forEach(function (field, index) {
            form.appendChild(fieldInput(field, index));
        });
        var error = element("p", "surface-form-error");
        error.setAttribute("role", "alert");
        error.hidden = true;
        form.appendChild(error);
        var submit = document.createElement("button");
        submit.type = "submit";
        submit.className = "surface-submit";
        submit.textContent = component.submit_label || "Continue";
        form.appendChild(submit);

        form.addEventListener("submit", function (event) {
            event.preventDefault();
            var values = {};
            var missing = [];
            fields.forEach(function (field, index) {
                var input = form.querySelectorAll("input, textarea, select")[index];
                if (!input) return;
                var key = field.id || "field_" + index;
                // Credential fields are handled by the integration endpoint;
                // never put their value on the surface event consumed by chat.
                if (input.type !== "password") values[key] = input.value;
                if (field.required && !String(input.value || "").trim()) {
                    missing.push(field.label || key);
                    input.setAttribute("aria-invalid", "true");
                } else {
                    input.removeAttribute("aria-invalid");
                }
            });
            if (missing.length) {
                error.hidden = false;
                error.textContent = gbT("chat-str-please-fill-in", "Please fill in: ") + missing.join(", ");
                var firstInvalid = form.querySelector('[aria-invalid="true"]');
                if (firstInvalid) firstInvalid.focus();
                return;
            }
            clearSecrets(form);
            error.hidden = true;
            submit.disabled = true;
            submit.textContent = gbT("chat-sending", "Sending…");
            var detail = {
                surface_id: context.surfaceId,
                action: component.submit_action || "submit",
                values: values,
            };
            window.dispatchEvent(new CustomEvent("gb-surface-submit", { detail: detail }));
            if (typeof onSubmit === "function") onSubmit(detail);
            window.setTimeout(function () {
                if (!form.isConnected) return;
                submit.textContent = gbT("chat-sent", "Sent");
                submit.classList.add("surface-submit-sent");
                form.querySelectorAll("input, textarea, select").forEach(function (field) {
                    field.disabled = true;
                });
            }, 400);
        });
        return form;
    }

    function renderPlan(component, context) {
        var wrapper = element("div", "surface-plan");
        wrapper.appendChild(element("h4", "", component.title || "Plan"));
        var steps = (component.steps || []).map(function (step, index) {
            return {
                id: step.id || "step-" + index,
                title: step.title || step.label || "Step " + (index + 1),
                description: step.description || "",
                status: step.status || "pending",
            };
        });
        var list = document.createElement("ol");
        list.className = "surface-plan-steps";
        function draw() {
            list.textContent = "";
            steps.forEach(function (step, index) {
                var item = document.createElement("li");
                item.setAttribute("data-status", step.status);
                var text = element("div", "surface-plan-title", step.title);
                item.appendChild(text);
                if (step.description) item.appendChild(element("div", "surface-help", step.description));
                var controls = element("div", "surface-plan-controls");
                var up = element("button", "", "Move up");
                up.type = "button";
                up.disabled = index === 0;
                up.addEventListener("click", function () {
                    var temp = steps[index - 1];
                    steps[index - 1] = steps[index];
                    steps[index] = temp;
                    draw();
                });
                var down = element("button", "", "Move down");
                down.type = "button";
                down.disabled = index === steps.length - 1;
                down.addEventListener("click", function () {
                    var temp = steps[index + 1];
                    steps[index + 1] = steps[index];
                    steps[index] = temp;
                    draw();
                });
                var remove = element("button", "", "Remove");
                remove.type = "button";
                remove.addEventListener("click", function () {
                    steps.splice(index, 1);
                    draw();
                });
                controls.appendChild(up);
                controls.appendChild(down);
                controls.appendChild(remove);
                item.appendChild(controls);
                list.appendChild(item);
            });
        }
        draw();
        wrapper.appendChild(list);
        var approve = element("button", "surface-submit", component.approve_label || "Approve plan");
        approve.type = "button";
        approve.addEventListener("click", function () {
            approve.disabled = true;
            var detail = { surface_id: context.surfaceId, action: "approve_plan", steps: steps };
            window.dispatchEvent(new CustomEvent("gb-surface-submit", { detail: detail }));
        });
        wrapper.appendChild(approve);
        return wrapper;
    }

    function renderDiff(component) {
        var pre = element("pre", "surface-diff");
        (component.diff || component.text || "").split("\n").forEach(function (line) {
            var row = element("span", "surface-diff-line");
            if (line.indexOf("+") === 0 && line.indexOf("+++") !== 0) row.className += " added";
            else if (line.indexOf("-") === 0 && line.indexOf("---") !== 0) row.className += " removed";
            row.textContent = line;
            pre.appendChild(row);
            pre.appendChild(document.createTextNode("\n"));
        });
        return pre;
    }

    function renderTabs(component, context, onSubmit) {
        var wrapper = element("div", "surface-tabs");
        var tabs = Array.isArray(component.tabs) ? component.tabs : [];
        var nav = element("div", "surface-tab-list");
        nav.setAttribute("role", "tablist");
        var panels = element("div", "surface-tab-panels");
        tabs.forEach(function (tab, index) {
            var button = element("button", "surface-tab", tab.label || "Tab " + (index + 1));
            button.type = "button";
            button.setAttribute("role", "tab");
            button.setAttribute("aria-selected", index === 0 ? "true" : "false");
            button.id = "surface-tab-" + index + "-" + Math.random().toString(36).slice(2, 6);
            var panel = element("div", "surface-tab-panel");
            panel.setAttribute("role", "tabpanel");
            panel.hidden = index !== 0;
            if (Array.isArray(tab.components)) {
                tab.components.forEach(function (child) {
                    panel.appendChild(SR._renderComponent(child, context, onSubmit));
                });
            } else {
                panel.textContent = tab.text || "";
            }
            button.addEventListener("click", function () {
                nav.querySelectorAll('[role="tab"]').forEach(function (node) {
                    node.setAttribute("aria-selected", "false");
                });
                panels.querySelectorAll('[role="tabpanel"]').forEach(function (node) {
                    node.hidden = true;
                });
                button.setAttribute("aria-selected", "true");
                panel.hidden = false;
            });
            nav.appendChild(button);
            panels.appendChild(panel);
        });
        wrapper.appendChild(nav);
        wrapper.appendChild(panels);
        return wrapper;
    }



    /* #3289 — the provider's own fields, rendered as a form in the message.
     *
     * chat-render.js resolves `app://integrations?provider=<id>` against the
     * catalogue and calls this with `profile.fields` already shaped for
     * `fieldInput` above; the field list, labels and secret flags are the
     * provider's, so there is no second form definition. Submitting posts the
     * same body the Integrations app posts (provider_slug, display_name,
     * auth_kind, secrets, configuration, granted_scopes, visibility) to the same
     * route, and reports success or failure in the card's live status region.
     */
    var CONNECT_ERRORS = {
        400: ["chat-connect-invalid", "The values were rejected. Review the fields and try again."],
        401: ["chat-connect-expired", "Your session expired. Sign in again and retry."],
        403: ["chat-connect-forbidden", "This workspace does not allow you to connect this provider."],
        409: ["chat-connect-exists", "This provider is already connected."],
        422: ["chat-connect-invalid", "The values were rejected. Review the fields and try again."],
        503: ["chat-connect-vault", "The credential vault is unavailable. Nothing was stored; try again shortly."],
    };

    /* The catalogue's `auth.fields`, exactly as the Integrations app reads
     * them — one entry per credential the provider declares. */
    function connectProfile(data, slug) {
        var provider = data && typeof data === "object" ? data : {};
        var auth = provider.auth && typeof provider.auth === "object" ? provider.auth : {};
        var fields = (Array.isArray(auth.fields) ? auth.fields : []).map(function (raw) {
            if (!raw || typeof raw !== "object" || !raw.key) return null;
            var kind = String(raw.input_type || "").toLowerCase();
            var secret = raw.secret === true || kind === "password";
            return {
                id: String(raw.key),
                label: String(raw.label || raw.key),
                type: secret ? "secret" : kind === "number" ? "number" : "text",
                required: raw.required !== false,
                placeholder: String(raw.placeholder || ""),
                secret: secret,
            };
        }).filter(Boolean);
        return {
            id: String(provider.id || slug),
            name: String(provider.name || provider.id || slug),
            method: String(auth.method || "").toLowerCase(),
            leastPrivilege: typeof auth.least_privilege === "string" ? auth.least_privilege : "",
            setupSteps: (Array.isArray(auth.setup_steps) ? auth.setup_steps : []).map(function (step) {
                return typeof step === "string" ? step : step && typeof step === "object"
                    ? String(step.description || step.title || step.label || "") : "";
            }).filter(Boolean),
            fields: fields,
        };
    }

    function connectText(key, fallback, params) {
        return typeof gbT === "function" ? gbT(key, fallback, params) : fallback;
    }

    /* The live region ships hidden so an idle card stays tight; reveal it
     * before writing, so the announcement carries the new text. */
    function connectSay(card, text, tone) {
        var node = card.querySelector("[data-gb-connect-status]");
        if (!node) return;
        node.hidden = !text;
        node.textContent = text || "";
        node.className = !text ? "surface-help" : tone === "ok"
            ? "surface-callout tone-success" : tone === "warn" ? "surface-callout tone-error" : "surface-callout";
    }

    function clearSecrets(form) {
        form.querySelectorAll('input[type="password"]').forEach(function (input) {
            input.value = "";
        });
    }
    function connectSubmit(card, profile, workspace, form) {
        var secrets = {};
        var configuration = {};
        var missing = [];
        profile.fields.forEach(function (field) {
            var input = form.elements[field.id];
            if (!input) return;
            input.removeAttribute("aria-invalid");
            if (!String(input.value || "").trim()) {
                if (field.required) {
                    missing.push(field.label);
                    input.setAttribute("aria-invalid", "true");
                }
                return;
            }
            if (field.secret) secrets[field.id] = String(input.value);
            else configuration[field.id] = String(input.value);
        });
        if (missing.length) {
            connectSay(card, connectText("chat-connect-missing", "Please fill in: { $list }", { list: missing.join(", ") }), "warn");
            var invalid = form.querySelector('[aria-invalid="true"]');
            if (invalid && typeof invalid.focus === "function") invalid.focus();
            return;
        }
        var submit = form.querySelector('button[type="submit"]');
        submit.disabled = true;
        connectSay(card, connectText("chat-connect-storing", "Storing the credential…"));
        var headers = { Accept: "application/json", "Content-Type": "application/json" };
        try {
            var token = typeof window.getChatAccessToken === "function" ? window.getChatAccessToken() : "";
            if (!token) token = sessionStorage.getItem("gb-access-token") || "";
            if (token) headers.Authorization = "Bearer " + token;
        } catch (error) {   }
        fetch(workspace.connections_url, {
            method: "POST",
            headers: headers,
            body: JSON.stringify({
                provider_slug: profile.id,
                display_name: connectText("chat-connect-display-name", "{ $name } connection", { name: profile.name }),
                auth_kind: ["keyless", "imap"].includes(profile.method) ? "protocol" : profile.method,
                secrets: secrets,
                configuration: configuration,
                granted_scopes: [],
                visibility: "private",
            }),
        }).then(function (response) {
            clearSecrets(form);
            return response.text().then(function (text) {
                var data = null;
                try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
                return { ok: response.ok, status: response.status, data: data };
            });
        }).then(function (result) {
            if (!result.ok) {
                submit.disabled = false;
                var known = CONNECT_ERRORS[result.status];
                connectSay(card, known ? connectText(known[0], known[1])
                    : connectText("chat-connect-failed", "The connection could not be created. Try again."), "warn");
                return;
            }
            form.setAttribute("data-gb-connect-complete", "true");
            form.querySelectorAll("input").forEach(function (input) {
                input.value = "";
                input.disabled = true;
            });
            submit.textContent = connectText("chat-connect-submit-done", "Connected");
            var id = result.data && result.data.id ? String(result.data.id) : "";
            connectSay(card, id ? connectText("chat-connect-done", "Connected. Connection { $id } is ready.", { id: id })
                : connectText("chat-connect-done-plain", "Connected and ready."), "ok");
        }).catch(function () {
            clearSecrets(form);
            submit.disabled = false;
            connectSay(card, connectText("chat-connect-failed",
                "The connection could not be created. Try again."), "warn");
        });
    }

    SR.renderConnect = function (card, profile, workspace) {
        var body = card.querySelector("[data-gb-connect-body]");
        if (!body) return;
        var form = document.createElement("form");
        form.className = "surface-form";
        form.noValidate = true;
        form.setAttribute("data-gb-connect-form", "true");
        profile.fields.forEach(function (field, index) { form.appendChild(fieldInput(field, index)); });
        var submit = element("button", "surface-submit", connectText("chat-connect-submit", "Connect securely"));
        submit.type = "submit";
        form.appendChild(submit);
        form.addEventListener("submit", function (event) {
            event.preventDefault();
            if (!form.getAttribute("data-gb-connect-complete") && !submit.disabled) {
                connectSubmit(card, profile, workspace, form);
            }
        });
        SR.renderConnectSteps(body, profile, form, connectText);
    };

    SR.renderConnectOAuth = function (card, profile, workspace) {
        var body = card.querySelector("[data-gb-connect-body]");
        if (!body) return;
        var link = element("a", "surface-submit", connectText("chat-connect-authorize", "Authorize { $name }", { name: profile.name }));
        link.target = "_blank";
        link.rel = "noopener";
        link.addEventListener("click", function () {
            try {
                window.sessionStorage.setItem("gb_oauth_resume", JSON.stringify({
                    provider_id: String(profile.id || ""), bot_id: String(workspace.bot_id || ""), started_at: Date.now()
                }));
            } catch (error) { /* Storage may be disabled. */ }
        });
        var resumeTarget = "/chat?gb_oauth_resume=" + encodeURIComponent(String(profile.id || "")) +
            "&gb_oauth_status=connected";
        link.href = "/api/bots/" + encodeURIComponent(String(workspace.bot_id || "")) +
            "/integrations/oauth/" + encodeURIComponent(profile.id) +
            "/start?return_to=" + encodeURIComponent(resumeTarget);
        SR.renderConnectSteps(body, profile, link, connectText);
    };

    SR.connectProfile = connectProfile;
    SR._renderForm = renderForm;
    SR._renderPlan = renderPlan;
    SR._renderDiff = renderDiff;
    SR._renderTabs = renderTabs;
})();
